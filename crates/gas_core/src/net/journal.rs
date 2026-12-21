//! What a client did ahead of the authority, and how to take it back.

use super::{NetEntityId, PeerId, PredictionKey};
use crate::attributes::Receipt;
use crate::identity::{AttributeId, CueHandle, EffectHandle, EntityId};
use crate::tags::TagId;
use crate::values::is_equal_approx;
use crate::world::World;
use std::collections::{BTreeMap, BTreeSet};
use std::iter::successors;
use std::num::NonZeroI64;

pub(super) const MAX_OPERATIONS: usize = 4096;
pub(super) const MAX_ENTITY_OPERATIONS: usize = 256;
pub(super) const MAX_WINDOWS: usize = 128;
const MAX_CHAIN: usize = 1024;

/// One write made ahead of the authority.
#[derive(Debug)]
pub(super) enum Change {
    Attribute {
        attribute: AttributeId,
        receipt: Receipt,
        /// The base and its revision as the write left them.
        base: f64,
        revision: u64,
        before_revision: u64,
    },
    Effect(EffectHandle),
    Cue(CueHandle),
    Tag {
        tag: TagId,
        old: u32,
        new: u32,
        revision: u64,
        before_revision: u64,
    },
}

#[derive(Debug)]
struct Entry {
    key: PredictionKey,
    entity: NetEntityId,
    change: Change,
}

/// What a reversal could not take back.
#[derive(Debug, Default)]
pub(super) struct Rejection {
    pub unresolved: BTreeSet<NetEntityId>,
}

#[derive(Debug, Default)]
pub(super) struct Journal {
    /// Oldest first.
    entries: Vec<Entry>,
    /// Predictions still waiting for an answer, oldest first.
    windows: Vec<(PredictionKey, NetEntityId)>,
    /// The prediction each one was made under.
    parents: BTreeMap<i64, i64>,
    issued: i64,
}

impl Journal {
    /// A key of its own, made under the newest open prediction.
    pub fn next_key(&mut self, peer: PeerId) -> Option<PredictionKey> {
        self.issued += 1;
        let value = NonZeroI64::new(self.issued)?;
        if let Some((parent, _)) = self.windows.last() {
            self.parents.insert(value.get(), parent.value.get());
        }
        Some(PredictionKey { peer, value })
    }

    /// The keys a key was made under, itself first.
    pub fn chain(&self, key: PredictionKey) -> impl Iterator<Item = i64> + '_ {
        successors(Some(key.value.get()), |value| {
            self.parents.get(value).copied()
        })
        .take(MAX_CHAIN)
    }

    fn under(&self, key: PredictionKey, candidate: PredictionKey) -> bool {
        candidate.peer == key.peer && self.chain(candidate).any(|at| at == key.value.get())
    }

    pub fn has_room(&self) -> bool {
        self.windows.len() < MAX_WINDOWS && self.entries.len() < MAX_OPERATIONS
    }

    pub fn open(&mut self, key: PredictionKey, entity: NetEntityId) -> bool {
        let open = self.has_room();
        if open {
            self.windows.push((key, entity));
        }
        open
    }

    pub fn close(&mut self, key: PredictionKey) {
        self.windows.retain(|(held, _)| *held != key);
        self.settle();
    }

    /// The key writes about `entity` go under now, if one is open for it and
    /// there is room for another.
    pub fn window(&self, entity: NetEntityId) -> Option<PredictionKey> {
        let (key, held) = self.windows.last()?;
        let of_entity = self.entries.iter().filter(|e| e.entity == entity).count();
        (*held == entity
            && self.entries.len() < MAX_OPERATIONS
            && of_entity < MAX_ENTITY_OPERATIONS)
            .then_some(*key)
    }

    pub fn record(&mut self, key: PredictionKey, entity: NetEntityId, change: Change) {
        self.entries.push(Entry {
            key,
            entity,
            change,
        });
    }

    /// The authority agreed: what was written under `key` stays.
    pub fn accept(&mut self, key: PredictionKey) {
        let gone: Vec<i64> = self.standing(key);
        self.entries.retain(|e| !gone.contains(&e.key.value.get()));
        self.windows
            .retain(|(held, _)| !gone.contains(&held.value.get()));
        self.settle();
    }

    /// Like `accept`, leaving what belongs to a request still unanswered.
    pub fn accept_separate(&mut self, key: PredictionKey, waiting: &BTreeSet<i64>) {
        let own = |candidate: PredictionKey| {
            for at in self.chain(candidate) {
                if at == key.value.get() {
                    return true;
                }
                if waiting.contains(&at) {
                    break;
                }
            }
            false
        };
        let gone: Vec<i64> = self
            .entries
            .iter()
            .filter(|e| own(e.key))
            .map(|e| e.key.value.get())
            .collect();
        self.entries.retain(|e| !gone.contains(&e.key.value.get()));
        self.close(key);
    }

    /// The values of `key` and of every key made under it.
    fn standing(&self, key: PredictionKey) -> Vec<i64> {
        self.entries
            .iter()
            .map(|e| e.key)
            .chain(self.windows.iter().map(|(held, _)| *held))
            .filter(|candidate| self.under(key, *candidate))
            .map(|candidate| candidate.value.get())
            .chain([key.value.get()])
            .collect()
    }

    /// Take back what was written under `key`, the newest first.
    pub fn reject(
        &mut self,
        key: PredictionKey,
        world: &mut World,
        resolve: impl Fn(NetEntityId) -> Option<EntityId>,
    ) -> Rejection {
        let gone = self.standing(key);
        let mut owed = Vec::new();
        let mut kept = Vec::new();
        for entry in self.entries.drain(..) {
            if gone.contains(&entry.key.value.get()) {
                owed.push(entry);
            } else {
                kept.push(entry);
            }
        }
        self.entries = kept;
        self.windows
            .retain(|(held, _)| !gone.contains(&held.value.get()));
        self.settle();
        let mut rejection = Rejection::default();
        owed.reverse();
        let mut index = 0;
        while index < owed.len() {
            let (newer, older) = owed.split_at_mut(index + 1);
            index += 1;
            let Some(entry) = newer.last() else {
                break;
            };
            let Some(entity) = resolve(entry.entity) else {
                rejection.unresolved.insert(entry.entity);
                continue;
            };
            if !reverse(world, entity, &entry.change) {
                rejection.unresolved.insert(entry.entity);
                continue;
            }
            for earlier in older.iter_mut().filter(|e| e.entity == entry.entity) {
                rebase(world, entity, &mut earlier.change, &entry.change);
            }
        }
        rejection
    }

    /// With nothing standing, no chain is needed any more.
    fn settle(&mut self) {
        if self.entries.is_empty() && self.windows.is_empty() {
            self.parents.clear();
        }
    }

    pub fn forget_entity(&mut self, entity: NetEntityId) {
        self.entries.retain(|e| e.entity != entity);
        self.windows.retain(|(_, held)| *held != entity);
        self.settle();
    }
}

fn reverse(world: &mut World, entity: EntityId, change: &Change) -> bool {
    match *change {
        Change::Attribute {
            attribute,
            receipt,
            base,
            revision,
            ..
        } => world.restore_predicted_base(entity, attribute, &receipt, base, revision),
        Change::Effect(handle) => world.remove_effect(handle, None).is_ok(),
        Change::Cue(handle) => world.remove_cue(entity, handle),
        Change::Tag {
            tag,
            old,
            new,
            revision,
            ..
        } => {
            let unchanged = world
                .tags(entity)
                .is_some_and(|held| held.revision() == revision && held.count_exact(tag) == new);
            unchanged && old != new && world.set_tag_count(entity, tag, old)
        }
    }
}

/// Undoing `newer` moved the revision that `older` was written against.
fn rebase(world: &World, entity: EntityId, older: &mut Change, newer: &Change) {
    match (older, newer) {
        (
            Change::Attribute {
                attribute,
                base,
                revision,
                ..
            },
            Change::Attribute {
                attribute: undone,
                receipt,
                before_revision,
                ..
            },
        ) if attribute == undone => {
            let held = world.attributes(entity);
            let now = held.and_then(|held| held.base_revision(*attribute));
            if *revision == *before_revision
                && is_equal_approx(*base, receipt.base_before())
                && let Some(now) = now
            {
                *revision = now;
            }
        }
        (
            Change::Tag {
                tag, new, revision, ..
            },
            Change::Tag {
                before_revision, ..
            },
        ) => {
            if let Some(held) = world.tags(entity)
                && *revision == *before_revision
                && held.count_exact(*tag) == *new
            {
                *revision = held.revision();
            }
        }
        _ => {}
    }
}
