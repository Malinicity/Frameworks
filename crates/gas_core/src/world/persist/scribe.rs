//! What commands and cues carry, written.
//!
//! Of the entities only the one being saved can be named, and of the things of the game only the
//! body it acts from, so naming them takes one mark and its handles become places in the record.
//! Anything else refuses the save.

use super::runs::Running;
use super::save;
use super::{BODY, DIRECT, GONE, GRANTED, ITSELF, NOBODY, PLANE, SPACE, SaveError, authored};
use crate::identity::{AbilityHandle, ActivationId, EffectHandle, EntityId};
use crate::net::Catalog;
use crate::signals::{Actor, CueParams, EffectContext, EventData, Place, TargetData, TargetHit};
use crate::tags::TagId;
use crate::world::World;
use crate::world::entity::Entity;
use snapshot::Writer;

/// Writes the values of one entity.
pub(super) struct Scribe<'a> {
    pub world: &'a World,
    pub writer: &'a mut Writer,
    pub catalog: &'a Catalog,
    pub entity: EntityId,
    pub held: &'a Entity,
    /// The effects and the abilities the record holds, in its order.
    pub effects: &'a [EffectHandle],
    pub abilities: &'a [AbilityHandle],
    pub runs: &'a [Running],
    /// The refusal for the run, command or cue being written.
    pub unsaved: SaveError,
}

impl Scribe<'_> {
    pub fn finite(&mut self, value: f64) -> Result<(), SaveError> {
        if !value.is_finite() {
            return Err(self.unsaved);
        }
        save::number(self.writer, value);
        Ok(())
    }

    fn singles(&mut self, values: &[f32]) -> Result<(), SaveError> {
        for value in values {
            if !value.is_finite() {
                return Err(self.unsaved);
            }
            self.writer.u32(value.to_bits());
        }
        Ok(())
    }

    fn own(&mut self, entity: Option<EntityId>) -> Result<(), SaveError> {
        self.writer.bool(entity.is_some());
        match entity {
            Some(entity) if entity != self.entity => Err(self.unsaved),
            _ => Ok(()),
        }
    }

    /// The body the entity acts from needs no name: the one bound at restore takes its place.
    fn actor(&mut self, actor: Option<Actor>) -> Result<(), SaveError> {
        let who = match actor {
            None => NOBODY,
            Some(Actor::Entity(entity)) if entity == self.entity => ITSELF,
            Some(actor) if actor == self.world.effect_target(self.entity) => BODY,
            // Another entity or thing of the running game is not there after a load.
            Some(_) => return Err(self.unsaved),
        };
        self.writer.u8(who);
        Ok(())
    }

    pub fn name(&mut self, tag: TagId) -> Result<(), SaveError> {
        save::text(self.writer, self.world.name_of(tag)?)
    }

    fn names(&mut self, tags: Option<&[TagId]>) -> Result<(), SaveError> {
        self.writer.bool(tags.is_some());
        match tags {
            Some(tags) => self.world.write_names(self.writer, tags),
            None => Ok(()),
        }
    }

    fn place(&mut self, at: usize) -> Result<(), SaveError> {
        self.writer
            .u16(u16::try_from(at).map_err(|_| SaveError::TooLarge)?);
        Ok(())
    }

    /// The effect that gives `handle` again, and its place among the grants of that effect.
    fn granted(&self, handle: AbilityHandle) -> Option<(usize, usize)> {
        self.effects.iter().enumerate().find_map(|(effect, &kept)| {
            let active = self.held.effect(kept)?;
            let at = active.granted_abilities().position(|own| own == handle)?;
            // A restore gives every grant, so the places match only if none was missing.
            (active.granted_abilities().count() == authored(&active.spec().definition.components))
                .then_some((effect, at))
        })
    }

    pub fn ability(&mut self, handle: AbilityHandle) -> Result<(), SaveError> {
        if handle.entity() != self.entity {
            return Err(self.unsaved);
        }
        let held = self
            .held
            .abilities
            .grants
            .iter()
            .any(|grant| grant.handle == handle && !grant.pending_remove && !grant.retiring);
        if !held {
            self.writer.u8(GONE);
        } else if let Some(at) = self.abilities.iter().position(|kept| *kept == handle) {
            self.writer.u8(DIRECT);
            self.place(at)?;
        } else {
            let (effect, at) = self.granted(handle).ok_or(self.unsaved)?;
            self.writer.u8(GRANTED);
            self.place(effect)?;
            self.place(at)?;
            // Which ability it was: the effect may grant others by the time this is read.
            let held = self.world.ability(handle).ok_or(self.unsaved)?;
            let id = held.definition.id.ok_or(self.unsaved)?;
            save::definition(self.writer, self.catalog, id)?;
        }
        Ok(())
    }

    /// The place of a run that is in the record. One that is not cannot be named.
    pub fn run(
        &mut self,
        handle: AbilityHandle,
        activation: ActivationId,
    ) -> Result<(), SaveError> {
        let at = self
            .runs
            .iter()
            .position(|run| run.handle == handle && run.activation == activation);
        self.place(at.ok_or(self.unsaved)?)
    }

    pub fn target(&mut self, data: &TargetData) -> Result<(), SaveError> {
        self.place(data.hits().len())?;
        for hit in data.hits() {
            self.hit(hit)?;
        }
        Ok(())
    }

    fn effect(&mut self, handle: EffectHandle) -> Result<(), SaveError> {
        if handle.entity() != self.entity {
            return Err(self.unsaved);
        }
        if self.held.effect(handle).is_none() {
            self.writer.u8(GONE);
            return Ok(());
        }
        let at = self.effects.iter().position(|kept| *kept == handle);
        let at = at.ok_or(self.unsaved)?;
        self.writer.u8(DIRECT);
        self.place(at)
    }

    pub fn context(&mut self, context: Option<&EffectContext>) -> Result<(), SaveError> {
        self.writer.bool(context.is_some());
        let Some(&EffectContext {
            instigator,
            causer,
            source_object,
            ability,
        }) = context
        else {
            return Ok(());
        };
        self.actor(instigator)?;
        self.actor(causer)?;
        self.actor(source_object)?;
        self.writer.bool(ability.is_some());
        match ability {
            Some(ability) => self.ability(ability),
            None => Ok(()),
        }
    }

    fn hit(&mut self, hit: &TargetHit) -> Result<(), SaveError> {
        let TargetHit {
            collider,
            entity,
            place,
        } = *hit;
        self.actor(collider)?;
        self.own(entity)?;
        self.writer.bool(place.is_some());
        match place {
            Some(Place::Plane { position, normal }) => {
                self.writer.u8(PLANE);
                self.singles(&position)?;
                self.singles(&normal)
            }
            Some(Place::Space { position, normal }) => {
                self.writer.u8(SPACE);
                self.singles(&position)?;
                self.singles(&normal)
            }
            None => Ok(()),
        }
    }

    pub fn event(&mut self, event: &EventData) -> Result<(), SaveError> {
        let EventData {
            tag,
            instigator,
            target,
            context,
            magnitude,
            instigator_tags,
            target_tags,
            target_data,
            origin,
        } = event;
        self.name(*tag)?;
        self.own(*instigator)?;
        self.own(*target)?;
        self.context(context.as_ref())?;
        self.finite(*magnitude)?;
        self.names(instigator_tags.as_deref())?;
        self.names(target_tags.as_deref())?;
        self.writer.bool(target_data.is_some());
        if let Some(data) = target_data {
            self.target(data)?;
        }
        self.writer.bool(origin.is_some());
        if let Some(origin) = origin {
            self.writer.u32(origin.0);
        }
        Ok(())
    }

    pub fn cue(&mut self, params: &CueParams) -> Result<(), SaveError> {
        let CueParams {
            tag,
            matched_tag,
            instigator,
            target,
            causer,
            source_object,
            hit,
            magnitude,
            raw_magnitude,
            normalized_magnitude,
            effect_level,
            ability_level,
            source_tags,
            target_tags,
            stack_count,
            location,
            // Given only to a cue that is executed, which no save holds.
            normal: _,
            effect,
        } = params;
        self.name(*tag)?;
        self.writer.bool(matched_tag.is_some());
        if let Some(matched) = matched_tag {
            self.name(*matched)?;
        }
        self.actor(*instigator)?;
        self.own(*target)?;
        self.actor(*causer)?;
        self.actor(*source_object)?;
        self.writer.bool(hit.is_some());
        if let Some(hit) = hit {
            self.hit(hit)?;
        }
        for value in [
            magnitude,
            raw_magnitude,
            normalized_magnitude,
            effect_level,
            ability_level,
        ] {
            self.finite(*value)?;
        }
        self.world.write_names(self.writer, source_tags)?;
        self.world.write_names(self.writer, target_tags)?;
        self.writer.u32(*stack_count);
        self.writer.bool(location.is_some());
        if let Some(location) = location {
            self.singles(location)?;
        }
        self.writer.bool(effect.is_some());
        match effect {
            Some(effect) => self.effect(*effect),
            None => Ok(()),
        }
    }
}
