//! Saving an entity and putting a save back, as bytes a game keeps where it keeps the rest.

use super::on_entity;
use crate::report::{refused as warn, report};
use crate::{AbilitySystemComponent, with_world};
use gas_core::values::RandomStream;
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

/// Work on the stream the world rolls on; false, and reported, when it cannot be reached.
fn on_stream(work: impl FnOnce(&mut RandomStream)) -> bool {
    let reached = with_world(|world| world.random_stream().map(work).is_some());
    match reached {
        Ok(true) => true,
        Ok(false) => {
            report(&["GAS_Core: the world rolls on a source that keeps no state."]);
            false
        }
        Err(error) => {
            report(&["GAS_Core: ", error.reason()]);
            false
        }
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

    /// Where the stream of the world's rolls is: the seed it was given, moved on by each draw.
    /// It is one for the whole game, the same from every component: a save keeps it beside the
    /// records of its entities. 0 when the world has no stream to read, which is reported.
    #[func]
    pub fn get_random_state(&self) -> i64 {
        let mut state = 0;
        on_stream(|stream| state = stream.state().cast_signed());
        state
    }

    /// Seeds the world's rolls, or puts back a state that was read: the same state gives the
    /// same rolls from there on. False when the world has no stream to set, which is reported.
    #[func]
    pub fn set_random_state(&self, state: i64) -> bool {
        on_stream(|stream| stream.set_state(state.cast_unsigned()))
    }

    /// A whole number between `from` and `to`, both included and in either order, drawn on the
    /// stream of the world's rolls: unlike the engine's `randi_range`, the same state gives it
    /// again. `from` when the world has no stream to draw on, which is reported.
    #[func]
    pub fn randi_range(&self, from: i64, to: i64) -> i64 {
        let mut drawn = from;
        on_stream(|stream| drawn = stream.randi_range(from, to));
        drawn
    }

    /// Puts a record of `save_state` on this entity, in place of all it holds; load its bag
    /// after. False, with the entity as it was, when the record is refused.
    #[func]
    pub fn load_state(&self, record: PackedByteArray) -> bool {
        let bytes = record.to_vec();
        on_entity(self, |world, library, entity| {
            match world.restore(entity, library.catalog(), &bytes) {
                Ok(skipped) => {
                    if !skipped.is_empty() {
                        let list = skipped.join(", ");
                        warn(&[
                            "GAS_Core: loaded without what the game no longer has: ",
                            &list,
                        ]);
                    }
                    true
                }
                Err(error) => {
                    warn(&["GAS_Core: not loaded: ", refused(error)]);
                    false
                }
            }
        })
    }
}
