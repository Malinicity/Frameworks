//! What commands and cues carry, read back for the entity that takes the record. Their handles
//! stay places in the record until what they name is back.

use super::WITH_GRANT_NAMES;
use super::load::{count, maybe, named_definition, number, skip, skip_definition};
use super::{BODY, DIRECT, GONE, GRANTED, ITSELF, NOBODY, PLANE, RestoreError, SPACE};
use crate::effects::{AbilityGrant, Component};
use crate::identity::EntityId;
use crate::signals::{Actor, CueParams, EffectContext, EventData, Origin};
use crate::signals::{Place, TargetData, TargetHit};
use crate::tags::TagId;
use crate::world::World;
use snapshot::{Reader, SnapshotError};
use std::rc::Rc;

/// Where a record holds a granted ability.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AbilityRef {
    /// It had left already, so nothing will answer to it.
    Gone,
    /// One of the saved abilities.
    Direct(usize),
    /// One of those a saved effect grants again: the effect and the place among its grants.
    Granted(usize, usize),
    /// One a kept effect no longer grants.
    Lapsed,
}

/// Where a record holds an effect.
#[derive(Clone, Copy)]
pub(super) enum EffectRef {
    Gone,
    Kept(usize),
}

/// A context whose ability is still a place in the record.
pub(super) struct SavedContext {
    pub context: EffectContext,
    pub ability: Option<AbilityRef>,
}

/// An event whose context is still to be given its handles.
pub(super) struct SavedEvent {
    pub event: EventData,
    pub context: Option<SavedContext>,
}

/// The parameters of a cue whose effect is still a place in the record.
pub(super) struct SavedCue {
    pub params: CueParams,
    pub effect: Option<EffectRef>,
}

/// One run of a record, its handles still places.
pub(super) struct SavedRun {
    pub ability: AbilityRef,
    pub cancelable: Option<bool>,
    pub committed: bool,
    pub effect: Option<SavedContext>,
    pub event: Option<SavedEvent>,
    /// What the behaviour wrote of itself.
    pub state: Vec<u8>,
    pub cues: Vec<SavedCue>,
}

fn invalid() -> RestoreError {
    RestoreError::Record(SnapshotError::Invalid)
}

pub(super) struct Scholar<'a, 'b> {
    pub world: &'a World,
    pub reader: &'a mut Reader<'b>,
    pub entity: EntityId,
    /// The components of each saved effect, none for a removed one, and how many abilities
    /// were saved.
    pub effects: &'a [Option<&'a [Component]>],
    pub abilities: usize,
    /// How many runs were saved, once they are read.
    pub runs: usize,
    pub skipped: &'a mut Vec<String>,
}

impl Scholar<'_, '_> {
    fn single<const N: usize>(&mut self) -> Result<[f32; N], RestoreError> {
        let mut values = [0.0; N];
        for value in &mut values {
            *value = f32::from_bits(self.reader.u32()?);
            if !value.is_finite() {
                return Err(invalid());
            }
        }
        Ok(values)
    }

    fn own(&mut self) -> Result<Option<EntityId>, RestoreError> {
        Ok(self.reader.bool()?.then_some(self.entity))
    }

    /// The body is the one bound now; with none, the entity, as for one that never had a body.
    fn actor(&mut self) -> Result<Option<Actor>, RestoreError> {
        match self.reader.u8()? {
            NOBODY => Ok(None),
            ITSELF => Ok(Some(Actor::Entity(self.entity))),
            BODY => Ok(Some(self.world.effect_target(self.entity))),
            _ => Err(invalid()),
        }
    }

    /// None for a tag the game no longer has, which is noted.
    pub fn name(&mut self) -> Result<Option<TagId>, RestoreError> {
        self.world.tag(self.reader, Some(&mut *self.skipped))
    }

    /// The tags of a list that the game still has.
    fn list(&mut self) -> Result<Vec<TagId>, RestoreError> {
        self.world.names(self.reader, Some(&mut *self.skipped))
    }

    fn names(&mut self) -> Result<Option<Vec<TagId>>, RestoreError> {
        if !self.reader.bool()? {
            return Ok(None);
        }
        self.list().map(Some)
    }

    fn place(&mut self, limit: usize) -> Result<usize, RestoreError> {
        let at = count(self.reader)?;
        if at < limit { Ok(at) } else { Err(invalid()) }
    }

    pub fn ability(&mut self) -> Result<AbilityRef, RestoreError> {
        match self.reader.u8()? {
            GONE => Ok(AbilityRef::Gone),
            DIRECT => self.place(self.abilities).map(AbilityRef::Direct),
            GRANTED => self.granted(),
            _ => Err(invalid()),
        }
    }

    /// Where a kept effect grants the saved ability now. One it no longer grants is noted.
    fn granted(&mut self) -> Result<AbilityRef, RestoreError> {
        let effect = self.place(self.effects.len())?;
        let at = count(self.reader)?;
        let saved = if self.reader.version() >= WITH_GRANT_NAMES {
            Some(named_definition(self.reader)?)
        } else {
            None
        };
        // What a removed effect granted is not known any more, and its removal is noted.
        let Some(components) = self.effects.get(effect).copied().flatten() else {
            return Ok(AbilityRef::Granted(effect, at));
        };
        let mut grants = components.iter().flat_map(|component| match component {
            Component::GrantAbilities(grants) => grants.as_slice(),
            _ => &[],
        });
        // An older record only has the place.
        let Some((id, name)) = saved else {
            return Ok(if grants.nth(at).is_some() {
                AbilityRef::Granted(effect, at)
            } else {
                skip(self.skipped, "ability granted at place", &at.to_string());
                AbilityRef::Lapsed
            });
        };
        let same = |grant: &AbilityGrant| grant.ability == id;
        let found = if grants.clone().nth(at).is_some_and(same) {
            Some(at)
        } else {
            grants.position(same)
        };
        Ok(match found {
            Some(at) => AbilityRef::Granted(effect, at),
            None => {
                skip_definition(self.skipped, "ability", (id, name));
                AbilityRef::Lapsed
            }
        })
    }

    /// The place of a saved run.
    pub fn run(&mut self) -> Result<usize, RestoreError> {
        self.place(self.runs)
    }

    pub fn target(&mut self) -> Result<TargetData, RestoreError> {
        let mut data = TargetData::new();
        for _ in 0..count(self.reader)? {
            data.push(self.hit()?);
        }
        Ok(data)
    }

    fn effect(&mut self) -> Result<EffectRef, RestoreError> {
        match self.reader.u8()? {
            GONE => Ok(EffectRef::Gone),
            DIRECT => self.place(self.effects.len()).map(EffectRef::Kept),
            _ => Err(invalid()),
        }
    }

    pub fn context(&mut self) -> Result<Option<SavedContext>, RestoreError> {
        if !self.reader.bool()? {
            return Ok(None);
        }
        let context = EffectContext {
            instigator: self.actor()?,
            causer: self.actor()?,
            source_object: self.actor()?,
            ability: None,
        };
        let ability = if self.reader.bool()? {
            Some(self.ability()?)
        } else {
            None
        };
        Ok(Some(SavedContext { context, ability }))
    }

    fn hit(&mut self) -> Result<TargetHit, RestoreError> {
        let collider = self.actor()?;
        let entity = self.own()?;
        let place = if self.reader.bool()? {
            Some(match self.reader.u8()? {
                PLANE => Place::Plane {
                    position: self.single()?,
                    normal: self.single()?,
                },
                SPACE => Place::Space {
                    position: self.single()?,
                    normal: self.single()?,
                },
                _ => return Err(invalid()),
            })
        } else {
            None
        };
        Ok(TargetHit {
            collider,
            entity,
            place,
        })
    }

    /// None for an event of a removed tag. It is read through all the same.
    pub fn event(&mut self) -> Result<Option<SavedEvent>, RestoreError> {
        let tag = self.name()?;
        let instigator = self.own()?;
        let target = self.own()?;
        let context = self.context()?;
        let magnitude = number(self.reader)?;
        let instigator_tags = self.names()?;
        let target_tags = self.names()?;
        let target_data = if self.reader.bool()? {
            Some(Rc::new(self.target()?))
        } else {
            None
        };
        let origin = maybe(self.reader, Reader::u32)?.map(Origin);
        Ok(tag.map(|tag| {
            let mut event = EventData::new(tag);
            event.instigator = instigator;
            event.target = target;
            event.magnitude = magnitude;
            event.instigator_tags = instigator_tags;
            event.target_tags = target_tags;
            event.target_data = target_data;
            event.origin = origin;
            SavedEvent { event, context }
        }))
    }

    /// None for a cue of a removed tag. It is read through all the same.
    pub fn cue(&mut self) -> Result<Option<SavedCue>, RestoreError> {
        let tag = self.name()?;
        let matched_tag = if self.reader.bool()? {
            self.name()?
        } else {
            None
        };
        let instigator = self.actor()?;
        let target = self.own()?;
        let causer = self.actor()?;
        let source_object = self.actor()?;
        let hit = if self.reader.bool()? {
            Some(self.hit()?)
        } else {
            None
        };
        let magnitude = number(self.reader)?;
        let raw_magnitude = number(self.reader)?;
        let normalized_magnitude = number(self.reader)?;
        let effect_level = number(self.reader)?;
        let ability_level = number(self.reader)?;
        let source_tags = self.list()?;
        let target_tags = self.list()?;
        let stack_count = self.reader.u32()?;
        let location = if self.reader.bool()? {
            Some(self.single()?)
        } else {
            None
        };
        let effect = if self.reader.bool()? {
            Some(self.effect()?)
        } else {
            None
        };
        Ok(tag.map(|tag| {
            let mut params = CueParams::new(tag);
            params.matched_tag = matched_tag;
            params.instigator = instigator;
            params.target = target;
            params.causer = causer;
            params.source_object = source_object;
            params.hit = hit;
            params.magnitude = magnitude;
            params.raw_magnitude = raw_magnitude;
            params.normalized_magnitude = normalized_magnitude;
            params.effect_level = effect_level;
            params.ability_level = ability_level;
            params.source_tags = source_tags;
            params.target_tags = target_tags;
            params.stack_count = stack_count;
            params.location = location;
            SavedCue { params, effect }
        }))
    }
}
