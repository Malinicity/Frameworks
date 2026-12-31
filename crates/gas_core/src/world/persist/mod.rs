//! One entity as a byte record, and back.
//!
//! The record holds what only the entity knows: base values, loose tags, the abilities granted to
//! it, the effects that hold, with their clocks, the cues started by hand, the runs that are going
//! and the queued commands. What someone else brought is not written, because whoever brought it
//! brings it again: what [`Derived`] names, what a holder of scopes put on it, what an effect
//! grants and the tags a running ability owns. An effect is added again and not applied, and a
//! run is put back and not activated, so nothing is executed or paid twice.
//!
//! A run is written only if its behaviour says how (`Ability::save_run`): what it was waiting for
//! is not kept by the world, the behaviour arms it again when it is told it was `restored`. A run
//! that says nothing refuses the save.

mod load;
mod pending;
mod restore;
mod runs;
mod save;
mod scholar;
mod scribe;

use crate::attributes::ModifierOp;
use crate::effects::Component;
use crate::identity::{AbilityHandle, AttributeId, CueHandle, EffectHandle};
use crate::tags::TagId;
use snapshot::SnapshotError;

const KIND: u32 = u32::from_le_bytes(*b"GAS1");
const VERSION: u16 = 4;
/// The first version that holds cues and commands, after the abilities.
const WITH_PENDING: u16 = 2;
/// The first version that writes the name of an effect or ability beside its id.
const WITH_NAMES: u16 = 3;
/// The first version that writes the name of a granted ability beside its place.
const WITH_GRANT_NAMES: u16 = 4;
/// The most a record of one entity may weigh.
pub const MAX_SNAPSHOT: usize = 1 << 20;
const MAX_NAME: usize = 256;

/// Where a saved effect finds its definition again.
const PUBLISHED: u8 = 0;
const COOLDOWN: u8 = 1;

/// How a command or a cue holds a handle: see `scholar::AbilityRef`.
const GONE: u8 = 0;
const DIRECT: u8 = 1;
const GRANTED: u8 = 2;

/// Who a cue or a context names: nobody, the entity saved or the body it acts from.
const NOBODY: u8 = 0;
const ITSELF: u8 = 1;
const BODY: u8 = 2;

/// The two kinds of place of a hit.
const PLANE: u8 = 0;
const SPACE: u8 = 1;

/// How many abilities an effect of these components grants.
fn authored(components: &[Component]) -> usize {
    components
        .iter()
        .map(|component| match component {
            Component::GrantAbilities(grants) => grants.len(),
            _ => 0,
        })
        .sum()
}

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
    /// A restore of the entity is not over: what is half back would be written as all it holds.
    Restoring,
    /// The catalog has no name for an attribute the entity holds.
    UnnamedAttribute(AttributeId),
    /// The table has no name for a tag the entity holds.
    UnnamedTag(TagId),
    /// No load could find the definition of this ability: register it in the library.
    UnknownAbility(AbilityHandle),
    /// No load could find the definition of this effect: register it in the library.
    UnknownEffect(EffectHandle),
    /// The queued command of this sequence number names what no load could give back: a run
    /// that is not going, another entity, a thing of the running game, something brought by
    /// another system or a number that is not finite.
    UnsavedCommand(u64),
    /// The same, for a cue started by hand or by a run.
    UnsavedCue(CueHandle),
    /// A run of this ability cannot go on after a load: its behaviour does not write it
    /// (`Ability::save_run`), it is in the middle of a call, its grant is leaving or is brought by
    /// another system, or what started it names what no load could give back.
    NotResumable(AbilityHandle),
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
    /// An ability would not take back the state of one of its runs.
    NotResumable,
    /// A restore of the entity is not over: a listener of it may not start another.
    Restoring,
}

impl From<SnapshotError> for RestoreError {
    fn from(error: SnapshotError) -> Self {
        Self::Record(error)
    }
}
