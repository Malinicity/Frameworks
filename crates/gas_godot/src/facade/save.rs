//! Saving an entity and putting a save back, as bytes a game keeps where it keeps the rest.

use super::on_entity;
use crate::AbilitySystemComponent;
use crate::report::{refused as warn, report};
use gas_core::world::{RestoreError, SaveError};
use godot::prelude::*;

fn unsaved(error: SaveError) -> &'static str {
    match error {
        SaveError::Gone => "the entity is gone",
        SaveError::Restoring => "a restore of it is not over",
        SaveError::UnnamedAttribute(_) => "an attribute of it has no name in the library",
        SaveError::UnnamedTag(_) => "a tag of it has no name",
        SaveError::UnknownAbility(_) => "an ability of it is not one of the library",
        SaveError::UnknownEffect(_) => "an effect on it is not one of the library",
        SaveError::UnsavedCommand(_) => "a queued command of it names what a load cannot give back",
        SaveError::UnsavedCue(_) => "a cue on it names what a load cannot give back",
        SaveError::NotResumable(_) => "an ability of it is running and cannot be resumed",
        SaveError::TooLarge => "it holds more than a record can",
    }
}

fn refused(error: RestoreError) -> &'static str {
    match error {
        RestoreError::Gone => "the entity is gone",
        RestoreError::Record(_) => "the bytes are not a whole record of an entity",
        RestoreError::UnknownName => "it names what this game or this entity does not have",
        RestoreError::Capacity => "it holds more than the entity has room for",
        RestoreError::Suppressed => "it holds abilities and the entity takes no grants",
        RestoreError::Instantiation => "an ability of it could not be built",
        RestoreError::NotResumable => "a running ability of it did not take its state back",
        RestoreError::Restoring => "another restore of it is not over",
    }
}

#[godot_api(secondary)]
impl AbilitySystemComponent {
    /// The entity as a record to keep: base values, loose tags, granted abilities, active effects
    /// with their clocks, cues started by hand, running abilities that write their state and
    /// queued commands. What worn items give is left out, so save the bag too. Empty when it could
    /// not be written.
    #[func]
    pub fn save_state(&self) -> PackedByteArray {
        let mut record = PackedByteArray::new();
        on_entity(self, |world, library, entity| {
            let Some(derived) = self.derived(world) else {
                report(&["GAS_Core: not saved while a bag is at work."]);
                return false;
            };
            match world.save(entity, library.catalog(), &derived) {
                Ok(bytes) => {
                    record = PackedByteArray::from(bytes);
                    true
                }
                Err(error) => {
                    report(&["GAS_Core: not saved: ", unsaved(error)]);
                    false
                }
            }
        });
        record
    }

    /// Puts a record of `save_state` on this entity, in place of all it holds; load its bag
    /// after. False, with the entity as it was, when the record is refused.
    #[func]
    pub fn load_state(&self, record: PackedByteArray) -> bool {
        let bytes = record.to_vec();
        on_entity(self, |world, library, entity| {
            match world.restore(entity, library.catalog(), &bytes) {
                Ok(()) => true,
                Err(error) => {
                    warn(&["GAS_Core: not loaded: ", refused(error)]);
                    false
                }
            }
        })
    }
}
