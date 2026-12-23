//! One entity as a byte record, and back.
//!
//! The record holds what only the entity knows: base values, loose tags, the abilities granted to
//! it and the effects that hold, with their clocks. What someone else brought is not written,
//! because whoever brought it brings it again: what [`Derived`] names, what a holder of scopes
//! put on it, what an effect grants and the tags a running ability owns. Runs, tasks, queued
//! commands and cues started by hand are not kept either. As in Unreal, where an effect that
//! reaches a client is added with its modifiers and tags and is not executed again.

mod load;
mod restore;
mod save;

use crate::attributes::ModifierOp;
use crate::identity::{AbilityHandle, AttributeId, EffectHandle};
use crate::tags::TagId;
use snapshot::SnapshotError;

const KIND: u32 = u32::from_le_bytes(*b"GAS1");
const VERSION: u16 = 1;
/// The most a record of one entity may weigh.
pub const MAX_SNAPSHOT: usize = 1 << 20;
const MAX_NAME: usize = 256;

/// Where a saved effect finds its definition again.
const PUBLISHED: u8 = 0;
const COOLDOWN: u8 = 1;

const OPERATIONS: [ModifierOp; 8] = [
    ModifierOp::Add,
    ModifierOp::Multiply,
    ModifierOp::Divide,
    ModifierOp::Override,
    ModifierOp::MultiplyAdditive,
    ModifierOp::DivideAdditive,
    ModifierOp::MultiplyCompound,
    ModifierOp::AddFinal,
];

/// What another system put on an entity and puts again after a load, such as what worn items
/// give. It is left out of the record.
#[derive(Clone, Debug, Default)]
pub struct Derived {
    abilities: Vec<AbilityHandle>,
    effects: Vec<EffectHandle>,
    tags: Vec<TagId>,
}

impl Derived {
    pub fn ability(&mut self, handle: AbilityHandle) {
        self.abilities.push(handle);
    }

    pub fn effect(&mut self, handle: EffectHandle) {
        self.effects.push(handle);
    }

    /// One hold of `tag`.
    pub fn tag(&mut self, tag: TagId) {
        self.tags.push(tag);
    }
}

/// Why an entity was not saved. Nothing of it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveError {
    /// The entity is gone or is being reset.
    Gone,
    /// The catalog has no name for an attribute the entity holds.
    UnnamedAttribute(AttributeId),
    /// The table has no name for a tag the entity holds.
    UnnamedTag(TagId),
    /// No load could find the definition of this ability: register it in the library.
    UnknownAbility(AbilityHandle),
    /// No load could find the definition of this effect: register it in the library.
    UnknownEffect(EffectHandle),
    /// The record would not fit.
    TooLarge,
}

/// Why a record was not restored. The entity is as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreError {
    /// The entity is gone or is being reset.
    Gone,
    /// The bytes are not a whole record of this kind.
    Record(SnapshotError),
    /// The record names something this game does not declare, or the entity does not hold.
    UnknownName,
    /// The record holds more than the entity has room for.
    Capacity,
    /// The record holds abilities and the entity takes no grants.
    Suppressed,
    /// An ability could not be built.
    Instantiation,
}

impl From<SnapshotError> for RestoreError {
    fn from(error: SnapshotError) -> Self {
        Self::Record(error)
    }
}
