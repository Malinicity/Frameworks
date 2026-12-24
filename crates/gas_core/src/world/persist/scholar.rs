//! What commands and cues carry, read back for the entity that takes the record. Their handles
//! stay places in the record until what they name is back.

use super::load::{count, maybe, number};
use super::{BODY, DIRECT, GONE, GRANTED, ITSELF, NOBODY, PLANE, RestoreError, SPACE, authored};
use crate::effects::Component;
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
    /// The components of each saved effect, and how many abilities were saved.
    pub effects: &'a [&'a [Component]],
    pub abilities: usize,
    /// How many runs were saved, once they are read.
    pub runs: usize,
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

    pub fn name(&mut self) -> Result<TagId, RestoreError> {
        self.world.tag(self.reader)
    }

    fn names(&mut self) -> Result<Option<Vec<TagId>>, RestoreError> {
        if !self.reader.bool()? {
            return Ok(None);
        }
        self.world.names(self.reader).map(Some)
    }

    fn place(&mut self, limit: usize) -> Result<usize, RestoreError> {
        let at = count(self.reader)?;
        if at < limit { Ok(at) } else { Err(invalid()) }
    }

    pub fn ability(&mut self) -> Result<AbilityRef, RestoreError> {
        match self.reader.u8()? {
            GONE => Ok(AbilityRef::Gone),
            DIRECT => self.place(self.abilities).map(AbilityRef::Direct),
            GRANTED => {
                let effect = self.place(self.effects.len())?;
                let grants = self.effects.get(effect).map_or(0, |held| authored(held));
                Ok(AbilityRef::Granted(effect, self.place(grants)?))
            }
            _ => Err(invalid()),
        }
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

    pub fn event(&mut self) -> Result<SavedEvent, RestoreError> {
        let mut event = EventData::new(self.name()?);
        event.instigator = self.own()?;
        event.target = self.own()?;
        let context = self.context()?;
        event.magnitude = number(self.reader)?;
        event.instigator_tags = self.names()?;
        event.target_tags = self.names()?;
        if self.reader.bool()? {
            event.target_data = Some(Rc::new(self.target()?));
        }
        event.origin = maybe(self.reader, Reader::u32)?.map(Origin);
        Ok(SavedEvent { event, context })
    }

    pub fn cue(&mut self) -> Result<SavedCue, RestoreError> {
        let mut params = CueParams::new(self.name()?);
        if self.reader.bool()? {
            params.matched_tag = Some(self.name()?);
        }
        params.instigator = self.actor()?;
        params.target = self.own()?;
        params.causer = self.actor()?;
        params.source_object = self.actor()?;
        if self.reader.bool()? {
            params.hit = Some(self.hit()?);
        }
        params.magnitude = number(self.reader)?;
        params.raw_magnitude = number(self.reader)?;
        params.normalized_magnitude = number(self.reader)?;
        params.effect_level = number(self.reader)?;
        params.ability_level = number(self.reader)?;
        params.source_tags = self.world.names(self.reader)?;
        params.target_tags = self.world.names(self.reader)?;
        params.stack_count = self.reader.u32()?;
        if self.reader.bool()? {
            params.location = Some(self.single()?);
        }
        let effect = if self.reader.bool()? {
            Some(self.effect()?)
        } else {
            None
        };
        Ok(SavedCue { params, effect })
    }
}
