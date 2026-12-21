//! What an entity can still take before a limit refuses.

use super::World;
use crate::identity::EntityId;

/// Free places of one entity, by kind.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Room {
    pub abilities: usize,
    pub effects: usize,
    pub modifiers: usize,
    /// Different tags, not counting the branches a tag adds to the family.
    pub tags: usize,
}

impl World {
    /// The places left, so a caller that must add several things can check
    /// first instead of undoing; none when the entity is gone.
    pub fn room(&self, id: EntityId) -> Option<Room> {
        let held = self.entity(id)?;
        let limits = &self.limits;
        Some(Room {
            abilities: usize::from(limits.abilities).saturating_sub(held.abilities.grants.len()),
            effects: usize::from(limits.effects).saturating_sub(held.effects.len()),
            modifiers: usize::from(limits.modifiers).saturating_sub(held.modifiers_held()),
            tags: held.tags.room(),
        })
    }
}
