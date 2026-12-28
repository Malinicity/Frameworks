//! Reading a record whole, and finding everything it names, before anything is touched.

use super::pending::SavedQueue;
use super::scholar::{SavedCue, SavedRun, Scholar};
use super::{COOLDOWN, KIND, MAX_NAME, MAX_SNAPSHOT, OPERATIONS, PUBLISHED, RestoreError};
use super::{VERSION, WITH_PENDING};
use crate::attributes::Contribution;
use crate::effects::{Clock, EffectContext, EffectDefinition, EffectSpec};
use crate::identity::{AttributeId, DefinitionId, EntityId};
use crate::net::Catalog;
use crate::tags::TagId;
use crate::world::{AbilityDefinition, GrantOptions, GrantSource, World};
use snapshot::{Reader, SnapshotError};
use std::rc::Rc;

/// What a record says, with every name resolved.
pub(super) struct Saved {
    pub tags: Vec<(TagId, u32)>,
    pub effects: Vec<SavedEffect>,
    pub bases: Vec<(AttributeId, f64)>,
    pub abilities: Vec<(Rc<AbilityDefinition>, GrantOptions)>,
    pub cues: Vec<SavedCue>,
    /// The runs that were going, the oldest first.
    pub runs: Vec<SavedRun>,
    /// None in a record of the first version, which leaves the queue as it is set.
    pub queue: Option<SavedQueue>,
}

/// One effect that held.
pub(super) struct SavedEffect {
    pub spec: EffectSpec,
    pub stack_count: u32,
    pub clock: Clock,
    pub inhibited: bool,
    pub contributions: Vec<Contribution>,
}

pub(super) fn number(reader: &mut Reader<'_>) -> Result<f64, SnapshotError> {
    let value = f64::from_bits(reader.u64()?);
    if value.is_finite() {
        Ok(value)
    } else {
        Err(SnapshotError::Invalid)
    }
}

pub(super) fn count(reader: &mut Reader<'_>) -> Result<usize, SnapshotError> {
    Ok(usize::from(reader.u16()?))
}

fn text<'a>(reader: &mut Reader<'a>) -> Result<&'a str, SnapshotError> {
    std::str::from_utf8(reader.bytes(MAX_NAME)?).map_err(|_| SnapshotError::Invalid)
}

/// What `read` makes, if the record says there is one.
pub(super) fn maybe<'a, T>(
    reader: &mut Reader<'a>,
    read: impl FnOnce(&mut Reader<'a>) -> Result<T, SnapshotError>,
) -> Result<Option<T>, SnapshotError> {
    if reader.bool()? {
        read(reader).map(Some)
    } else {
        Ok(None)
    }
}

fn definition_id(reader: &mut Reader<'_>) -> Result<DefinitionId, RestoreError> {
    DefinitionId::new(reader.u32()?).ok_or(RestoreError::Record(SnapshotError::Invalid))
}

fn attribute(reader: &mut Reader<'_>, catalog: &Catalog) -> Result<AttributeId, RestoreError> {
    catalog
        .attribute_id(text(reader)?)
        .ok_or(RestoreError::UnknownName)
}

impl World {
    pub(super) fn decode(
        &self,
        entity: EntityId,
        catalog: &Catalog,
        bytes: &[u8],
    ) -> Result<Saved, RestoreError> {
        let mut reader = Reader::open(bytes, KIND, VERSION, MAX_SNAPSHOT)?;
        let tags = self.read_tags(&mut reader)?;
        let effects = self.read_effects(&mut reader, entity, catalog)?;
        let held = self.attributes(entity).ok_or(RestoreError::Gone)?;
        let mut bases = Vec::new();
        for _ in 0..count(&mut reader)? {
            let id = attribute(&mut reader, catalog)?;
            held.base(id).ok_or(RestoreError::UnknownName)?;
            bases.push((id, number(&mut reader)?));
        }
        let abilities = self.read_abilities(&mut reader)?;
        let mut cues = Vec::new();
        let mut runs = Vec::new();
        let mut queue = None;
        if reader.version() >= WITH_PENDING {
            let components: Vec<_> = effects
                .iter()
                .map(|effect| effect.spec.definition.components.as_slice())
                .collect();
            let (read, going, waiting) = Self::read_pending(&mut Scholar {
                world: self,
                reader: &mut reader,
                entity,
                effects: &components,
                abilities: abilities.len(),
                runs: 0,
            })?;
            cues = read;
            runs = going;
            queue = Some(waiting);
        }
        reader.end()?;
        Ok(Saved {
            tags,
            effects,
            bases,
            abilities,
            cues,
            runs,
            queue,
        })
    }

    pub(super) fn tag(&self, reader: &mut Reader<'_>) -> Result<TagId, RestoreError> {
        self.table
            .find(text(reader)?)
            .ok_or(RestoreError::UnknownName)
    }

    pub(super) fn names(&self, reader: &mut Reader<'_>) -> Result<Vec<TagId>, RestoreError> {
        let mut tags = Vec::new();
        for _ in 0..count(reader)? {
            tags.push(self.tag(reader)?);
        }
        Ok(tags)
    }

    fn read_tags(&self, reader: &mut Reader<'_>) -> Result<Vec<(TagId, u32)>, RestoreError> {
        let mut tags = Vec::new();
        for _ in 0..count(reader)? {
            let tag = self.tag(reader)?;
            tags.push((tag, reader.u32()?));
        }
        Ok(tags)
    }

    fn read_definition(
        &self,
        reader: &mut Reader<'_>,
    ) -> Result<Rc<EffectDefinition>, RestoreError> {
        let found = match reader.u8()? {
            PUBLISHED => self.definition(definition_id(reader)?),
            COOLDOWN => {
                let ability = self.ability_definition(definition_id(reader)?);
                let at = usize::from(reader.u8()?);
                ability.and_then(|ability| ability.cooldowns().nth(at).map(Rc::clone))
            }
            _ => return Err(SnapshotError::Invalid.into()),
        };
        found.ok_or(RestoreError::UnknownName)
    }

    fn read_effects(
        &self,
        reader: &mut Reader<'_>,
        entity: EntityId,
        catalog: &Catalog,
    ) -> Result<Vec<SavedEffect>, RestoreError> {
        let mut effects = Vec::new();
        for _ in 0..count(reader)? {
            let definition = self.read_definition(reader)?;
            let level = number(reader)?;
            let duration = number(reader)?;
            let period = number(reader)?;
            let turns = reader.u32()?;
            let stack_count = reader.u32()?;
            let clock = Clock {
                time_remaining: number(reader)?,
                turns_remaining: reader.u32()?,
                elapsed: number(reader)?,
                completed_ticks: reader.u64()?,
                period_origin: number(reader)?,
            };
            let inhibited = reader.bool()?;
            let from_self = reader.bool()?;
            let context = if from_self {
                EffectContext::from(self.effect_target(entity))
            } else {
                EffectContext::default()
            };
            let mut spec = EffectSpec::new(definition, context, level);
            spec.source = from_self.then_some(entity);
            spec.duration = duration;
            spec.period = period;
            spec.turns = turns;
            spec.stack_count = stack_count;
            for _ in 0..count(reader)? {
                let tag = self.tag(reader)?;
                spec.set_by_caller(tag, number(reader)?);
            }
            for _ in 0..count(reader)? {
                let modifier = usize::from(reader.u16()?);
                spec.overrides.push((modifier, number(reader)?));
            }
            spec.dynamic_tags = self.names(reader)?;
            spec.passed_in_tags = self.names(reader)?;
            if reader.bool()? {
                spec.source_tags = Some(Rc::new(self.names(reader)?));
            }
            spec.register_captures();
            let mut taken = Vec::new();
            for _ in 0..count(reader)? {
                taken.push(maybe(reader, number)?);
            }
            if !spec.captures.put_back(&taken) {
                return Err(RestoreError::UnknownName);
            }
            let mut contributions = Vec::new();
            for _ in 0..count(reader)? {
                contributions.push(Contribution {
                    attribute: attribute(reader, catalog)?,
                    op: *OPERATIONS
                        .get(usize::from(reader.u8()?))
                        .ok_or(RestoreError::Record(SnapshotError::Invalid))?,
                    magnitude: number(reader)?,
                    channel: reader.u8()?,
                    modifier_index: reader.u32()?,
                    application: 0,
                });
            }
            effects.push(SavedEffect {
                spec,
                stack_count,
                clock,
                inhibited,
                contributions,
            });
        }
        Ok(effects)
    }

    fn read_abilities(
        &self,
        reader: &mut Reader<'_>,
    ) -> Result<Vec<(Rc<AbilityDefinition>, GrantOptions)>, RestoreError> {
        let mut abilities = Vec::new();
        for _ in 0..count(reader)? {
            let definition = self
                .ability_definition(definition_id(reader)?)
                .ok_or(RestoreError::UnknownName)?;
            let level = number(reader)?;
            let input_id = maybe(reader, Reader::u32)?;
            let input_action = maybe(reader, text)?.map(Rc::from);
            let source = maybe(reader, text)?.map(|name| GrantSource::Named(Rc::from(name)));
            let options = GrantOptions {
                level,
                input_id,
                input_action,
                source,
                dynamic_tags: self.names(reader)?,
            };
            abilities.push((definition, options));
        }
        Ok(abilities)
    }
}
