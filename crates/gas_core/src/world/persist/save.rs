//! Writing the record of one entity.

use super::runs::running;
use super::scribe::Scribe;
use super::{COOLDOWN, Derived, KIND, MAX_NAME, MAX_SNAPSHOT, OPERATIONS, PUBLISHED};
use super::{SaveError, VERSION};
use crate::attributes::Contribution;
use crate::effects::EffectDefinition;
use crate::identity::{AbilityHandle, AttributeId, DefinitionId, EffectHandle, EntityId};
use crate::net::Catalog;
use crate::tags::TagId;
use crate::world::entity::Entity;
use crate::world::{AbilityDefinition, GrantSource, World};
use snapshot::Writer;
use std::rc::Rc;

/// How a load finds the definition of an effect again.
enum Found {
    Published(DefinitionId),
    Cooldown(DefinitionId, u8),
}

pub(super) fn number(writer: &mut Writer, value: f64) {
    writer.u64(value.to_bits());
}

pub(super) fn count(writer: &mut Writer, length: usize) -> Result<(), SaveError> {
    writer.u16(u16::try_from(length).map_err(|_| SaveError::TooLarge)?);
    Ok(())
}

pub(super) fn text(writer: &mut Writer, value: &str) -> Result<(), SaveError> {
    writer
        .bytes(value.as_bytes())
        .map_err(|_| SaveError::TooLarge)
}

/// The id of a definition and its name, which says what a later game no longer has. The name
/// is empty when the catalog has none that a load would read.
pub(super) fn definition(
    writer: &mut Writer,
    catalog: &Catalog,
    id: DefinitionId,
) -> Result<(), SaveError> {
    writer.u32(id.value());
    let name = catalog.name(id).filter(|name| name.len() <= MAX_NAME);
    text(writer, name.map_or("", |name| name))
}

impl World {
    /// The entity as one record, with the names `catalog` gives its attributes. What `derived`
    /// names is left out, and so is everything else another system brings again by itself.
    pub fn save(
        &self,
        entity: EntityId,
        catalog: &Catalog,
        derived: &Derived,
    ) -> Result<Vec<u8>, SaveError> {
        let held = self.accepting(entity).ok_or(SaveError::Gone)?;
        if held.loading {
            return Err(SaveError::Restoring);
        }
        let effects = kept_effects(held, derived);
        let abilities = kept_abilities(held, derived);
        let runs = running(held);
        let mut writer = Writer::new(KIND, VERSION);
        self.write_tags(&mut writer, held, derived)?;
        self.write_effects(&mut writer, entity, held, catalog, &effects)?;
        write_attributes(&mut writer, held, catalog)?;
        self.write_abilities(&mut writer, held, catalog, &abilities)?;
        self.write_pending(&mut Scribe {
            world: self,
            writer: &mut writer,
            catalog,
            entity,
            held,
            effects: &effects,
            abilities: &abilities,
            runs: &runs,
            unsaved: SaveError::Gone,
        })?;
        let bytes = writer.finish().map_err(|_| SaveError::TooLarge)?;
        if bytes.len() > MAX_SNAPSHOT {
            return Err(SaveError::TooLarge);
        }
        Ok(bytes)
    }

    pub(super) fn name_of(&self, tag: TagId) -> Result<&str, SaveError> {
        self.table.name(tag).ok_or(SaveError::UnnamedTag(tag))
    }

    pub(super) fn write_names(&self, writer: &mut Writer, tags: &[TagId]) -> Result<(), SaveError> {
        count(writer, tags.len())?;
        for &tag in tags {
            text(writer, self.name_of(tag)?)?;
        }
        Ok(())
    }

    /// The holds of each tag that nobody brings again: what is held, less what effects grant,
    /// what running abilities own, what holders of scopes keep and what `derived` names.
    fn write_tags(
        &self,
        writer: &mut Writer,
        held: &Entity,
        derived: &Derived,
    ) -> Result<(), SaveError> {
        let times = |tags: &[TagId], tag: TagId| tags.iter().filter(|other| **other == tag).count();
        let mut loose = Vec::new();
        for (tag, holds) in held.tags.tags() {
            let granted: usize = held
                .effects
                .iter()
                .filter(|active| active.attached && !active.scoped)
                .map(|active| times(&active.granted_tags, tag))
                .sum();
            let owned: usize = held
                .abilities
                .grants
                .iter()
                .filter(|grant| grant.active > 0)
                .map(|grant| times(&grant.definition.activation_owned_tags, tag))
                .sum();
            let brought = granted + owned + times(&derived.tags, tag);
            let brought = u32::try_from(brought).map_err(|_| SaveError::TooLarge)?;
            let left = holds
                .saturating_sub(held.tags.protected_count(tag))
                .saturating_sub(brought);
            if left > 0 {
                loose.push((tag, left));
            }
        }
        count(writer, loose.len())?;
        for (tag, holds) in loose {
            text(writer, self.name_of(tag)?)?;
            writer.u32(holds);
        }
        Ok(())
    }

    fn found(&self, definition: &Rc<EffectDefinition>) -> Option<Found> {
        let published = definition.id.filter(|id| {
            self.definition(*id)
                .is_some_and(|known| Rc::ptr_eq(&known, definition))
        });
        if let Some(id) = published {
            return Some(Found::Published(id));
        }
        // A cooldown is written inside the ability that starts it.
        self.ability_definitions.iter().find_map(|ability| {
            let at = ability
                .cooldowns()
                .position(|cooldown| Rc::ptr_eq(cooldown, definition))?;
            Some(Found::Cooldown(ability.id?, u8::try_from(at).ok()?))
        })
    }

    fn write_effects(
        &self,
        writer: &mut Writer,
        entity: EntityId,
        held: &Entity,
        catalog: &Catalog,
        kept: &[EffectHandle],
    ) -> Result<(), SaveError> {
        count(writer, kept.len())?;
        for &handle in kept {
            let active = held.effect(handle).ok_or(SaveError::Gone)?;
            let spec = &active.spec;
            match self.found(&spec.definition) {
                Some(Found::Published(id)) => {
                    writer.u8(PUBLISHED);
                    definition(writer, catalog, id)?;
                }
                Some(Found::Cooldown(id, at)) => {
                    writer.u8(COOLDOWN);
                    definition(writer, catalog, id)?;
                    writer.u8(at);
                }
                None => return Err(SaveError::UnknownEffect(handle)),
            }
            number(writer, spec.level);
            number(writer, spec.duration);
            number(writer, spec.period);
            writer.u32(spec.turns);
            writer.u32(active.stack_count);
            let clock = active.clock();
            number(writer, clock.time_remaining);
            writer.u32(clock.turns_remaining);
            number(writer, clock.elapsed);
            writer.u64(clock.completed_ticks);
            number(writer, clock.period_origin);
            writer.bool(active.inhibited);
            // Another entity is not there to be named after a load.
            writer.bool(spec.source == Some(entity));
            count(writer, spec.callers.len())?;
            for &(tag, value) in &spec.callers {
                text(writer, self.name_of(tag)?)?;
                number(writer, value);
            }
            count(writer, spec.overrides.len())?;
            for &(modifier, value) in &spec.overrides {
                writer.u16(u16::try_from(modifier).map_err(|_| SaveError::TooLarge)?);
                number(writer, value);
            }
            self.write_names(writer, &spec.dynamic_tags)?;
            self.write_names(writer, &spec.passed_in_tags)?;
            writer.bool(spec.source_tags.is_some());
            if let Some(tags) = &spec.source_tags {
                self.write_names(writer, tags)?;
            }
            count(writer, spec.captures.taken().count())?;
            for taken in spec.captures.taken() {
                writer.bool(taken.is_some());
                if let Some(value) = taken {
                    number(writer, value);
                }
            }
            write_contributions(writer, &active.contributions, catalog)?;
        }
        Ok(())
    }

    fn known(&self, definition: &Rc<AbilityDefinition>) -> Option<DefinitionId> {
        definition.id.filter(|id| {
            self.ability_definition(*id)
                .is_some_and(|known| Rc::ptr_eq(&known, definition))
        })
    }

    fn write_abilities(
        &self,
        writer: &mut Writer,
        held: &Entity,
        catalog: &Catalog,
        kept: &[AbilityHandle],
    ) -> Result<(), SaveError> {
        count(writer, kept.len())?;
        for &handle in kept {
            let grant = held
                .abilities
                .grants
                .iter()
                .find(|grant| grant.handle == handle)
                .ok_or(SaveError::Gone)?;
            let id = self
                .known(&grant.definition)
                .ok_or(SaveError::UnknownAbility(grant.handle))?;
            definition(writer, catalog, id)?;
            number(writer, grant.level);
            writer.bool(grant.input_id.is_some());
            if let Some(input) = grant.input_id {
                writer.u32(input);
            }
            writer.bool(grant.input_action.is_some());
            if let Some(action) = &grant.input_action {
                text(writer, action)?;
            }
            // A source that is a thing of the running game is not kept.
            let source = match &grant.source {
                Some(GrantSource::Named(name)) => Some(name),
                _ => None,
            };
            writer.bool(source.is_some());
            if let Some(name) = source {
                text(writer, name)?;
            }
            self.write_names(writer, &grant.dynamic_tags)?;
        }
        Ok(())
    }
}

/// The effects the record holds, in their order.
fn kept_effects(held: &Entity, derived: &Derived) -> Vec<EffectHandle> {
    held.effects
        .iter()
        .filter(|active| !active.scoped)
        .filter_map(|active| active.handle())
        .filter(|handle| !derived.effects.contains(handle))
        .collect()
}

/// The abilities the record holds, in their order.
fn kept_abilities(held: &Entity, derived: &Derived) -> Vec<AbilityHandle> {
    held.abilities
        .grants
        .iter()
        .filter(|grant| !grant.pending_remove && !grant.retiring)
        .filter(|grant| !derived.abilities.contains(&grant.handle))
        // An effect that still holds gives again what it granted.
        .filter(|grant| match grant.source {
            Some(GrantSource::Effect(effect)) => !held.effect(effect).is_some_and(|active| {
                active
                    .granted_abilities()
                    .any(|granted| granted == grant.handle)
            }),
            _ => true,
        })
        .map(|grant| grant.handle)
        .collect()
}

fn attribute_name(catalog: &Catalog, wanted: AttributeId) -> Result<&str, SaveError> {
    catalog
        .attributes()
        .find(|(_, id)| *id == wanted)
        .map(|(name, _)| &**name)
        .ok_or(SaveError::UnnamedAttribute(wanted))
}

/// The base values. A meta value lasts no longer than the effect that writes it.
fn write_attributes(
    writer: &mut Writer,
    held: &Entity,
    catalog: &Catalog,
) -> Result<(), SaveError> {
    let kept: Vec<_> = held
        .attributes
        .readings()
        .filter(|(_, reading)| !reading.meta)
        .collect();
    count(writer, kept.len())?;
    for (id, reading) in kept {
        text(writer, attribute_name(catalog, id)?)?;
        number(writer, reading.base);
    }
    Ok(())
}

fn write_contributions(
    writer: &mut Writer,
    contributions: &[Contribution],
    catalog: &Catalog,
) -> Result<(), SaveError> {
    count(writer, contributions.len())?;
    for made in contributions {
        text(writer, attribute_name(catalog, made.attribute)?)?;
        let operation = OPERATIONS.iter().position(|op| *op == made.op);
        let operation = operation.and_then(|at| u8::try_from(at).ok());
        writer.u8(operation.ok_or(SaveError::TooLarge)?);
        number(writer, made.magnitude);
        writer.u8(made.channel);
        writer.u32(made.modifier_index);
    }
    Ok(())
}
