//! How often an entity holds each tag, and each branch of the tags.

use super::{TagId, TagTable};

/// Room for the branches of each declared tag.
const BRANCHES_PER_TAG: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Match {
    Exact,
    /// The tag or any tag below it.
    Hierarchical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagChange {
    None,
    Added,
    Incremented,
    Decremented,
    Removed,
    /// There is no room for another tag; nothing changed.
    Refused,
}

/// What the listeners of a component are told, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagNotice {
    Added(TagId),
    Removed(TagId),
    CountChanged(TagId, u32),
    FamilyCountChanged(TagId, u32),
    FamilyPresenceChanged(TagId, bool),
}

#[derive(Debug)]
pub struct TagCounts {
    /// In the order the tags were first held.
    exact: Vec<(TagId, u32)>,
    family: Vec<(TagId, u32)>,
    capacity: usize,
    revision: u64,
}

fn held(entries: &[(TagId, u32)], tag: TagId) -> u32 {
    entries
        .iter()
        .find(|entry| entry.0 == tag)
        .map_or(0, |entry| entry.1)
}

fn position(entries: &[(TagId, u32)], tag: TagId) -> Option<usize> {
    entries.iter().position(|entry| entry.0 == tag)
}

impl TagCounts {
    /// Storage for `capacity` different tags, reserved now.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            exact: Vec::with_capacity(capacity),
            family: Vec::with_capacity(capacity.saturating_mul(BRANCHES_PER_TAG)),
            capacity,
            revision: 0,
        }
    }

    /// Different tags that can still be added.
    pub fn room(&self) -> usize {
        self.capacity.saturating_sub(self.exact.len())
    }

    pub fn add(&mut self, table: &TagTable, tag: TagId) -> TagChange {
        let change = if let Some(entry) = self.exact.iter_mut().find(|entry| entry.0 == tag) {
            entry.1 = entry.1.saturating_add(1);
            TagChange::Incremented
        } else {
            let new = table
                .family(tag)
                .filter(|member| held(&self.family, *member) == 0)
                .count();
            let room = self.capacity.saturating_mul(BRANCHES_PER_TAG);
            if self.exact.len() >= self.capacity || self.family.len() + new > room {
                return TagChange::Refused;
            }
            self.exact.push((tag, 1));
            TagChange::Added
        };
        for member in table.family(tag) {
            match self.family.iter_mut().find(|entry| entry.0 == member) {
                Some(entry) => entry.1 = entry.1.saturating_add(1),
                None => self.family.push((member, 1)),
            }
        }
        self.revision += 1;
        change
    }

    fn release(&mut self, table: &TagTable, tag: TagId, wanted: u32) -> TagChange {
        let Some(index) = position(&self.exact, tag) else {
            return TagChange::None;
        };
        let Some(entry) = self.exact.get_mut(index) else {
            return TagChange::None;
        };
        let amount = wanted.min(entry.1);
        entry.1 -= amount;
        let gone = entry.1 == 0;
        if gone {
            self.exact.remove(index);
        }
        for member in table.family(tag) {
            let Some(index) = position(&self.family, member) else {
                continue;
            };
            let Some(entry) = self.family.get_mut(index) else {
                continue;
            };
            entry.1 = entry.1.saturating_sub(amount);
            if entry.1 == 0 {
                self.family.swap_remove(index);
            }
        }
        self.revision += 1;
        if gone {
            TagChange::Removed
        } else {
            TagChange::Decremented
        }
    }

    pub fn remove(&mut self, table: &TagTable, tag: TagId) -> TagChange {
        self.release(table, tag, 1)
    }

    /// Drop a tag whatever its count.
    pub fn clear(&mut self, table: &TagTable, tag: TagId) -> TagChange {
        self.release(table, tag, u32::MAX)
    }

    pub fn clear_all(&mut self) {
        self.exact.clear();
        self.family.clear();
        self.revision += 1;
    }

    /// Hold `tag` exactly `wanted` times, one step at a time so that each can
    /// be announced. False when there is no room, and then nothing changed.
    pub fn set_exact(
        &mut self,
        table: &TagTable,
        tag: TagId,
        wanted: u32,
        mut step: impl FnMut(&Self, TagChange),
    ) -> bool {
        while self.count_exact(tag) != wanted {
            let change = if self.count_exact(tag) < wanted {
                self.add(table, tag)
            } else {
                self.remove(table, tag)
            };
            if matches!(change, TagChange::None | TagChange::Refused) {
                return false;
            }
            step(self, change);
        }
        true
    }

    /// Tell what a change of `tag` means, the tag first and then its branches.
    pub fn announce(
        &self,
        table: &TagTable,
        tag: TagId,
        change: TagChange,
        mut hear: impl FnMut(TagNotice),
    ) {
        match change {
            TagChange::Added => {
                hear(TagNotice::Added(tag));
                hear(TagNotice::CountChanged(tag, self.count_exact(tag)));
            }
            TagChange::Incremented | TagChange::Decremented => {
                hear(TagNotice::CountChanged(tag, self.count_exact(tag)));
            }
            TagChange::Removed => hear(TagNotice::Removed(tag)),
            TagChange::None | TagChange::Refused => return,
        }
        for member in table.family(tag) {
            let total = self.count(member);
            hear(TagNotice::FamilyCountChanged(member, total));
            if change == TagChange::Added && total == 1 {
                hear(TagNotice::FamilyPresenceChanged(member, true));
            } else if change == TagChange::Removed && total == 0 {
                hear(TagNotice::FamilyPresenceChanged(member, false));
            }
        }
    }

    pub fn count_exact(&self, tag: TagId) -> u32 {
        held(&self.exact, tag)
    }

    /// Holds of the tag and of every tag below it.
    pub fn count(&self, tag: TagId) -> u32 {
        held(&self.family, tag)
    }

    pub fn has(&self, tag: TagId, rule: Match) -> bool {
        match rule {
            Match::Exact => self.count_exact(tag) > 0,
            Match::Hierarchical => self.count(tag) > 0,
        }
    }

    pub fn has_any(&self, tags: &[TagId]) -> bool {
        tags.iter().any(|tag| self.count(*tag) > 0)
    }

    pub fn has_all(&self, tags: &[TagId]) -> bool {
        tags.iter().all(|tag| self.count(*tag) > 0)
    }

    pub fn tags(&self) -> impl Iterator<Item = (TagId, u32)> + '_ {
        self.exact.iter().copied()
    }

    /// Moves with every change, so that a reading can tell it is out of date.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Make every earlier reading out of date.
    pub(crate) fn retire(&mut self) {
        self.revision += 1;
    }
}
