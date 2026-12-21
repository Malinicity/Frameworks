//! Writes made ahead of an authority, keeping what is needed to undo them.

use super::World;
use crate::attributes::Receipt;
use crate::identity::{AttributeId, EntityId};
use crate::tags::TagId;
use crate::values::is_equal_approx;

/// A base value as a predicted write found and left it.
pub(crate) struct WrittenBase {
    pub receipt: Receipt,
    pub base: f64,
    pub revision: u64,
    pub before_revision: u64,
}

/// A tag count as a predicted write found and left it.
pub(crate) struct WrittenTag {
    pub old: u32,
    pub revision: u64,
    pub before_revision: u64,
}

impl World {
    pub(crate) fn predict_base(
        &mut self,
        entity: EntityId,
        attribute: AttributeId,
        requested: f64,
    ) -> Option<WrittenBase> {
        let held = self.attributes(entity)?;
        let receipt = held.receipt(attribute)?;
        let before_revision = held.base_revision(attribute)?;
        self.set_base(entity, attribute, requested).ok()?;
        let held = self.attributes(entity)?;
        Some(WrittenBase {
            receipt,
            base: held.base(attribute)?,
            revision: held.base_revision(attribute)?,
            before_revision,
        })
    }

    /// Put a predicted base back if nobody has written it since.
    pub(crate) fn restore_predicted_base(
        &mut self,
        entity: EntityId,
        attribute: AttributeId,
        receipt: &Receipt,
        expected: f64,
        revision: u64,
    ) -> bool {
        let unchanged = self.attributes(entity).is_some_and(|held| {
            held.base_revision(attribute) == Some(revision)
                && held
                    .base(attribute)
                    .is_some_and(|base| is_equal_approx(base, expected))
        });
        unchanged
            && self
                .set_base(entity, attribute, receipt.base_before())
                .is_ok()
    }

    pub(crate) fn predict_tag(
        &mut self,
        entity: EntityId,
        tag: TagId,
        wanted: u32,
    ) -> Option<WrittenTag> {
        let held = self.tags(entity)?;
        let (old, before_revision) = (held.count_exact(tag), held.revision());
        if !self.set_tag_count(entity, tag, wanted) {
            return None;
        }
        Some(WrittenTag {
            old,
            revision: self.tags(entity)?.revision(),
            before_revision,
        })
    }
}
