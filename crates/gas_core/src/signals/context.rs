//! Who or what caused something.

use crate::identity::{AbilityHandle, EntityId};

/// A host object that is no entity keeps the number its host gave it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Actor {
    Entity(EntityId),
    Object(u64),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EffectContext {
    pub instigator: Option<Actor>,
    pub causer: Option<Actor>,
    pub source_object: Option<Actor>,
    pub ability: Option<AbilityHandle>,
}

impl EffectContext {
    /// The instigator causes it unless another causer is named.
    pub fn from(instigator: Actor) -> Self {
        Self {
            instigator: Some(instigator),
            causer: Some(instigator),
            ..Self::default()
        }
    }
}
