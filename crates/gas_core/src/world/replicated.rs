//! Taking the values and tags an authority sent, all of them or none.

use super::World;
use crate::identity::{AttributeId, EntityId};
use crate::net::{Catalog, MOST_TAG_MUTATIONS, NetState};
use crate::tags::TagId;
use std::collections::BTreeMap;

/// An attribute with the values that arrived for it.
struct Row {
    attribute: AttributeId,
    base: Option<f64>,
    current: Option<f64>,
}

impl World {
    pub(crate) fn take_state(
        &mut self,
        state: &NetState,
        catalog: &Catalog,
        entity: EntityId,
    ) -> bool {
        if self.accepting(entity).is_none() {
            return false;
        }
        let (Some(rows), Some(tags)) = (
            self.arriving_values(state, catalog, entity),
            self.arriving_tags(state, entity),
        ) else {
            return false;
        };
        let mut receipts = self.receipts();
        let mut undo: Vec<(TagId, u32)> = Vec::new();
        for &(tag, wanted) in &tags {
            let before = self.tags(entity).map_or(0, |held| held.count_exact(tag));
            if !self.stage_tag_count(entity, tag, wanted, &mut receipts) {
                let mut unheard = self.receipts();
                for &(tag, count) in undo.iter().rev() {
                    self.stage_tag_count(entity, tag, count, &mut unheard);
                }
                self.publish_nothing(unheard);
                self.publish_nothing(receipts);
                return false;
            }
            undo.push((tag, before));
        }
        let mut moved = super::lend(&mut self.scratch.mutations);
        if let Some(held) = self.entity_mut(entity) {
            // Whatever was predicted from the old counts cannot be undone.
            held.tags.retire();
            for row in &rows {
                if let Ok(made) =
                    held.attributes
                        .apply_replicated(row.attribute, row.base, row.current)
                {
                    moved.push(made);
                }
            }
        }
        self.publish_attributes(entity, moved, None);
        self.publish_tags(entity, receipts);
        true
    }

    /// The values to write, or nothing when one of them cannot be.
    fn arriving_values(
        &mut self,
        state: &NetState,
        catalog: &Catalog,
        entity: EntityId,
    ) -> Option<Vec<Row>> {
        let mut rows: BTreeMap<AttributeId, Row> = BTreeMap::new();
        let arriving = state
            .attributes
            .iter()
            .map(|(name, value)| (name, Some(*value), None))
            .chain(
                state
                    .current_attributes
                    .iter()
                    .map(|(name, value)| (name, None, Some(*value))),
            );
        for (name, base, current) in arriving {
            let attribute = catalog.attribute_id(name)?;
            let row = rows.entry(attribute).or_insert(Row {
                attribute,
                base: None,
                current: None,
            });
            row.base = row.base.or(base);
            row.current = row.current.or(current);
        }
        let held = &mut self.entity_mut(entity)?.attributes;
        for row in rows.values_mut() {
            held.current(row.attribute)?;
            if let (Some(base), None) = (row.base, row.current) {
                let write = held.stage_base_write(row.attribute, base).ok()?;
                row.current = Some(
                    held.evaluate(row.attribute, Some(&write), &[], None)
                        .ok()?
                        .value,
                );
            }
        }
        for (limited, bound) in held.dependent_bounds() {
            let prospective = |id: AttributeId| {
                let row = rows.get(&id);
                let base = row.and_then(|row| row.base).or_else(|| held.base(id));
                let current = row.and_then(|row| row.current).or_else(|| held.current(id));
                base.zip(current)
            };
            let (base, current) = prospective(limited)?;
            let (_, ceiling) = prospective(bound)?;
            if base > ceiling || current > ceiling {
                return None;
            }
        }
        Some(rows.into_values().collect())
    }

    /// The count each named tag has to end with.
    fn arriving_tags(&self, state: &NetState, entity: EntityId) -> Option<Vec<(TagId, u32)>> {
        let held = self.tags(entity)?;
        let mut wanted: BTreeMap<TagId, u32> = BTreeMap::new();
        for (name, count) in &state.tags {
            if wanted.insert(self.table.find(name)?, *count).is_some() {
                return None;
            }
        }
        for name in &state.removed_tags {
            wanted.insert(self.table.find(name)?, 0);
        }
        if !state.delta {
            for (tag, _) in held.tags() {
                wanted.entry(tag).or_insert(0);
            }
        }
        let work: u64 = wanted
            .iter()
            .map(|(&tag, &count)| u64::from(count.abs_diff(held.count_exact(tag))))
            .sum();
        (work <= MOST_TAG_MUTATIONS).then(|| wanted.into_iter().collect())
    }
}
