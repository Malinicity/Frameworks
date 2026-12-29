//! A whole-number balance changed in two steps: written first, told afterwards,
//! so that a caller can commit what was bought with it before anyone hears.

use super::World;
use crate::attributes::{AttributeError, BaseWrite, Mutation, WholeRefusal};
use crate::identity::{AttributeId, EntityId};

/// A balance checked and not written yet.
#[derive(Clone, Copy, Debug)]
pub struct WholeWrite {
    entity: EntityId,
    write: BaseWrite,
}

/// A balance written and not told yet.
#[derive(Debug)]
#[must_use = "listeners are told by `publish_whole`"]
pub struct WholeWritten {
    entity: EntityId,
    made: Mutation,
}

impl World {
    /// Checks that the base of `attribute` can move by `delta`, changing nothing.
    pub fn stage_whole(
        &self,
        entity: EntityId,
        attribute: AttributeId,
        delta: i64,
    ) -> Result<WholeWrite, WholeRefusal> {
        let held = self.attributes(entity).ok_or(WholeRefusal::NoAttribute)?;
        let write = held.stage_whole(attribute, delta)?;
        Ok(WholeWrite { entity, write })
    }

    /// Writes the balance and tells nobody. Nothing is written when it answers an error.
    pub fn commit_whole(&mut self, staged: WholeWrite) -> Result<WholeWritten, AttributeError> {
        let held = self
            .entity_mut(staged.entity)
            .ok_or(AttributeError::NotFound)?;
        let made = held.attributes.commit_whole(&staged.write)?;
        Ok(WholeWritten {
            entity: staged.entity,
            made,
        })
    }

    /// Composes what depends on the balance and tells what moved.
    pub fn publish_whole(&mut self, written: WholeWritten) {
        let WholeWritten { entity, made } = written;
        let moved = self.recompose(entity);
        if made.current_changed {
            self.publish_attribute(entity, made, None);
        }
        self.publish_attributes(entity, moved, None);
    }
}
