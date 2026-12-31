//! Reading a record whole, and finding everything it names, before anything is touched.

use super::pending::SavedQueue;
use super::scholar::{SavedCue, SavedRun, Scholar};
use super::{COOLDOWN, KIND, MAX_NAME, MAX_SNAPSHOT, OPERATIONS, PUBLISHED, RestoreError};
use super::{VERSION, WITH_NAMES, WITH_PENDING};
use crate::attributes::Contribution;
use crate::effects::{Clock, EffectContext, EffectDefinition, EffectSpec};
use crate::identity::{AttributeId, DefinitionId, EntityId};
use crate::net::Catalog;
use crate::tags::TagId;
use crate::world::{AbilityDefinition, GrantOptions, GrantSource, World};
use snapshot::{Reader, SnapshotError};
use std::rc::Rc;

/// One granted ability, none for one the game no longer has.
pub(super) type SavedGrant = Option<(Rc<AbilityDefinition>, GrantOptions)>;

/// What a record says, with every name resolved.
pub(super) struct Saved {
    pub tags: Vec<(TagId, u32)>,
    /// In the places of the record, which commands and cues name: none where it was removed.
    pub effects: Vec<Option<SavedEffect>>,
    pub bases: Vec<(AttributeId, f64)>,
    pub abilities: Vec<SavedGrant>,
    pub cues: Vec<SavedCue>,
    /// The runs that were going, the oldest first.
    pub runs: Vec<SavedRun>,
    /// None in a record of the first version, which leaves the queue as it is set.
    pub queue: Option<SavedQueue>,
    /// What the record names and the game no longer has, each said once.
    pub skipped: Vec<String>,
}

pub(super) fn skip(skipped: &mut Vec<String>, kind: &str, name: &str) {
    let said = [kind, " ", name].concat();
    if !skipped.contains(&said) {
        skipped.push(said);
    }
}

/// The modifiers of removed attributes are gone from the definition: what follows them moves up.
fn close_gaps(spec: &mut EffectSpec, contributions: &mut [Contribution], gone: &[u32]) {
    for made in contributions {
        let below = gone.iter().filter(|&&other| other < made.modifier_index);
        let index = made.modifier_index;
        made.modifier_index = below.fold(index, |index, _| index.saturating_sub(1));
    }
    spec.overrides.retain_mut(|(index, _)| {
        let Ok(at) = u32::try_from(*index) else {
            return true;
        };
        let below = gone.iter().filter(|&&other| other < at).count();
        *index = index.saturating_sub(below);
        !gone.contains(&at)
    });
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

/// The id of a saved effect or ability and the name it was saved under.
pub(super) fn named_definition<'a>(
    reader: &mut Reader<'a>,
) -> Result<(DefinitionId, &'a str), RestoreError> {
    let id = definition_id(reader)?;
    let name = if reader.version() >= WITH_NAMES {
        text(reader)?
    } else {
        ""
    };
    Ok((id, name))
}

/// Note a definition that is gone: by its name, or by its number if the record holds none.
pub(super) fn skip_definition(
    skipped: &mut Vec<String>,
    kind: &str,
    (id, name): (DefinitionId, &str),
) {
    if name.is_empty() {
        skip(skipped, kind, &["#", &id.value().to_string()].concat());
    } else {
        skip(skipped, kind, name);
    }
}

/// None for an attribute the game no longer has, which is noted.
fn attribute(
    reader: &mut Reader<'_>,
    catalog: &Catalog,
    skipped: &mut Vec<String>,
) -> Result<Option<AttributeId>, RestoreError> {
    let name = text(reader)?;
    let found = catalog.attribute_id(name);
    if found.is_none() {
        skip(skipped, "attribute", name);
    }
    Ok(found)
}

impl World {
    pub(super) fn decode(
        &self,
        entity: EntityId,
        catalog: &Catalog,
        bytes: &[u8],
    ) -> Result<Saved, RestoreError> {
        let mut reader = Reader::open(bytes, KIND, VERSION, MAX_SNAPSHOT)?;
        let mut skipped = Vec::new();
        let tags = self.read_tags(&mut reader, &mut skipped)?;
        let (effects, unfit) = self.read_effects(&mut reader, entity, catalog, &mut skipped)?;
        let held = self.attributes(entity).ok_or(RestoreError::Gone)?;
        let mut bases = Vec::new();
        let named = count(&mut reader)?;
        for _ in 0..named {
            let id = attribute(&mut reader, catalog, &mut skipped)?;
            let value = number(&mut reader)?;
            let Some(id) = id else { continue };
            held.base(id).ok_or(RestoreError::UnknownName)?;
            bases.push((id, value));
        }
        // A record none of whose attributes are known is another game's, and captures that no
        // longer fit are only explained by a removed attribute.
        let removed = skipped.iter().any(|said| said.starts_with("attribute "));
        if (named > 0 && bases.is_empty()) || (!unfit.is_empty() && !removed) {
            return Err(RestoreError::UnknownName);
        }
        for name in unfit {
            skip(&mut skipped, "captured values of effect", &name);
        }
        let abilities = self.read_abilities(&mut reader, &mut skipped)?;
        let mut cues = Vec::new();
        let mut runs = Vec::new();
        let mut queue = None;
        if reader.version() >= WITH_PENDING {
            let components: Vec<_> = effects
                .iter()
                .map(|effect| {
                    let definition = effect.as_ref().map(|effect| &effect.spec.definition);
                    definition.map(|definition| definition.components.as_slice())
                })
                .collect();
            let (read, going, waiting) = Self::read_pending(&mut Scholar {
                world: self,
                reader: &mut reader,
                entity,
                effects: &components,
                abilities: abilities.len(),
                runs: 0,
                skipped: &mut skipped,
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
            skipped,
        })
    }

    /// None for a tag the game no longer has. It is noted, unless what names it is gone too.
    pub(super) fn tag(
        &self,
        reader: &mut Reader<'_>,
        skipped: Option<&mut Vec<String>>,
    ) -> Result<Option<TagId>, RestoreError> {
        let name = text(reader)?;
        let found = self.table.find(name);
        if let (None, Some(skipped)) = (found, skipped) {
            skip(skipped, "tag", name);
        }
        Ok(found)
    }

    /// The tags of a list that the game still has.
    pub(super) fn names(
        &self,
        reader: &mut Reader<'_>,
        mut skipped: Option<&mut Vec<String>>,
    ) -> Result<Vec<TagId>, RestoreError> {
        let mut tags = Vec::new();
        for _ in 0..count(reader)? {
            tags.extend(self.tag(reader, skipped.as_deref_mut())?);
        }
        Ok(tags)
    }

    fn read_tags(
        &self,
        reader: &mut Reader<'_>,
        skipped: &mut Vec<String>,
    ) -> Result<Vec<(TagId, u32)>, RestoreError> {
        let mut tags = Vec::new();
        for _ in 0..count(reader)? {
            let name = text(reader)?;
            let holds = reader.u32()?;
            match self.table.find(name) {
                Some(tag) => tags.push((tag, holds)),
                None => skip(skipped, "tag", name),
            }
        }
        Ok(tags)
    }

    /// None for an effect the game no longer has, which is noted.
    fn read_definition(
        &self,
        reader: &mut Reader<'_>,
        skipped: &mut Vec<String>,
    ) -> Result<Option<Rc<EffectDefinition>>, RestoreError> {
        Ok(match reader.u8()? {
            PUBLISHED => {
                let saved = named_definition(reader)?;
                let found = self.definition(saved.0);
                if found.is_none() {
                    skip_definition(skipped, "effect", saved);
                }
                found
            }
            COOLDOWN => {
                let saved = named_definition(reader)?;
                let at = usize::from(reader.u8()?);
                let ability = self.ability_definition(saved.0);
                let found = ability.and_then(|ability| ability.cooldowns().nth(at).map(Rc::clone));
                if found.is_none() {
                    skip_definition(skipped, "effect cooldown of", saved);
                }
                found
            }
            _ => return Err(SnapshotError::Invalid.into()),
        })
    }

    fn read_effects(
        &self,
        reader: &mut Reader<'_>,
        entity: EntityId,
        catalog: &Catalog,
        skipped: &mut Vec<String>,
    ) -> Result<(Vec<Option<SavedEffect>>, Vec<String>), RestoreError> {
        let mut effects = Vec::new();
        // The effects whose captures no longer fit, by the name of their definition.
        let mut unfit = Vec::new();
        for _ in 0..count(reader)? {
            // A removed effect is read through all the same, and nothing is made of it.
            let definition = self.read_definition(reader, skipped)?;
            let kept = definition.is_some();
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
            let mut callers = Vec::new();
            for _ in 0..count(reader)? {
                let tag = self.tag(reader, kept.then_some(&mut *skipped))?;
                let value = number(reader)?;
                callers.extend(tag.map(|tag| (tag, value)));
            }
            let mut overrides = Vec::new();
            for _ in 0..count(reader)? {
                overrides.push((usize::from(reader.u16()?), number(reader)?));
            }
            let dynamic_tags = self.names(reader, kept.then_some(&mut *skipped))?;
            let passed_in_tags = self.names(reader, kept.then_some(&mut *skipped))?;
            let source_tags = if reader.bool()? {
                let tags = self.names(reader, kept.then_some(&mut *skipped))?;
                Some(Rc::new(tags))
            } else {
                None
            };
            let mut taken = Vec::new();
            for _ in 0..count(reader)? {
                taken.push(maybe(reader, number)?);
            }
            let mut contributions = Vec::new();
            let mut gone = Vec::new();
            for _ in 0..count(reader)? {
                let id = attribute(reader, catalog, skipped)?;
                let op = *OPERATIONS
                    .get(usize::from(reader.u8()?))
                    .ok_or(RestoreError::Record(SnapshotError::Invalid))?;
                let magnitude = number(reader)?;
                let channel = reader.u8()?;
                let modifier_index = reader.u32()?;
                match id {
                    Some(attribute) => contributions.push(Contribution {
                        attribute,
                        op,
                        magnitude,
                        channel,
                        modifier_index,
                        application: 0,
                    }),
                    None => gone.push(modifier_index),
                }
            }
            let Some(definition) = definition else {
                effects.push(None);
                continue;
            };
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
            for (tag, value) in callers {
                spec.set_by_caller(tag, value);
            }
            spec.overrides.extend(overrides);
            spec.dynamic_tags = dynamic_tags;
            spec.passed_in_tags = passed_in_tags;
            spec.source_tags = source_tags;
            spec.register_captures();
            if !spec.captures.put_back(&taken) {
                let name = spec.definition.id.and_then(|id| catalog.name(id));
                unfit.push(name.map_or("of a cooldown", |name| name).to_owned());
            }
            close_gaps(&mut spec, &mut contributions, &gone);
            effects.push(Some(SavedEffect {
                spec,
                stack_count,
                clock,
                inhibited,
                contributions,
            }));
        }
        Ok((effects, unfit))
    }

    fn read_abilities(
        &self,
        reader: &mut Reader<'_>,
        skipped: &mut Vec<String>,
    ) -> Result<Vec<SavedGrant>, RestoreError> {
        let mut abilities = Vec::new();
        for _ in 0..count(reader)? {
            let saved = named_definition(reader)?;
            let definition = self.ability_definition(saved.0);
            if definition.is_none() {
                skip_definition(skipped, "ability", saved);
            }
            let level = number(reader)?;
            let input_id = maybe(reader, Reader::u32)?;
            let input_action = maybe(reader, text)?.map(Rc::from);
            let source = maybe(reader, text)?.map(|name| GrantSource::Named(Rc::from(name)));
            let kept = definition.is_some();
            let options = GrantOptions {
                level,
                input_id,
                input_action,
                source,
                dynamic_tags: self.names(reader, kept.then_some(&mut *skipped))?,
            };
            abilities.push(definition.map(|definition| (definition, options)));
        }
        Ok(abilities)
    }
}
