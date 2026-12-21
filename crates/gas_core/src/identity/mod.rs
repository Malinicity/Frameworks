//! Identities that are never rebound: a stale or foreign one names nothing.

mod entity;
mod handles;

pub use entity::{EntityId, EntitySlots};
pub use handles::{
    AbilityHandle, ActivationId, CueHandle, EffectHandle, Handles, PredictionKey, Sequence, TaskId,
};

use crate::values::string_hash;

/// Names a definition on both ends of a connection. Zero names none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DefinitionId(u32);

impl DefinitionId {
    pub fn new(value: u32) -> Option<Self> {
        (value != 0).then_some(Self(value))
    }

    /// The identity the original gives a definition saved at `path`.
    pub fn from_path(path: &str) -> Option<Self> {
        if path.is_empty() {
            return None;
        }
        Self::new(string_hash(path))
    }

    pub fn value(self) -> u32 {
        self.0
    }
}

/// An attribute by number; the attribute table gives the numbers out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AttributeId(u16);

impl AttributeId {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    pub fn value(self) -> u16 {
        self.0
    }
}
