//! Entities live in numbered slots; a generation tells two tenants apart, and
//! the issuer tells the slots of one world from those of another.

use std::num::NonZeroU64;
use std::sync::atomic::{AtomicU64, Ordering};

/// A number no other set of slots of this library has had, or none when they are spent.
fn new_issuer() -> Option<NonZeroU64> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let next = NEXT
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |held| {
            held.checked_add(1)
        })
        .ok()?;
    NonZeroU64::new(next)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntityId {
    slot: u32,
    generation: u32,
    /// Which set of slots made it. Last, so that the order inside one world is the slot's.
    issuer: NonZeroU64,
}

impl EntityId {
    pub fn slot(self) -> u32 {
        self.slot
    }
}

#[derive(Debug)]
struct Slot {
    generation: u32,
    live: bool,
}

/// The entities of a world, as many as were declared.
#[derive(Debug)]
pub struct EntitySlots {
    slots: Vec<Slot>,
    free: Vec<u32>,
    capacity: u32,
    issuer: NonZeroU64,
}

impl EntitySlots {
    /// `None` when the library has made as many sets of slots as numbers there are.
    pub fn with_capacity(capacity: u32) -> Option<Self> {
        Some(Self {
            issuer: new_issuer()?,
            slots: Vec::with_capacity(capacity as usize),
            free: Vec::with_capacity(capacity as usize),
            capacity,
        })
    }

    pub fn allocate(&mut self) -> Option<EntityId> {
        if let Some(slot) = self.free.pop() {
            let entry = self.slots.get_mut(slot as usize)?;
            entry.live = true;
            let generation = entry.generation;
            return Some(EntityId {
                slot,
                generation,
                issuer: self.issuer,
            });
        }
        let slot = u32::try_from(self.slots.len())
            .ok()
            .filter(|slot| *slot < self.capacity)?;
        self.slots.push(Slot {
            generation: 1,
            live: true,
        });
        Some(EntityId {
            slot,
            generation: 1,
            issuer: self.issuer,
        })
    }

    pub fn contains(&self, id: EntityId) -> bool {
        if id.issuer != self.issuer {
            return false;
        }
        self.slots
            .get(id.slot as usize)
            .is_some_and(|entry| entry.live && entry.generation == id.generation)
    }

    /// A slot that has used every generation is retired, never rebound.
    pub fn release(&mut self, id: EntityId) -> bool {
        if !self.contains(id) {
            return false;
        }
        let Some(entry) = self.slots.get_mut(id.slot as usize) else {
            return false;
        };
        entry.live = false;
        if let Some(next) = entry.generation.checked_add(1) {
            entry.generation = next;
            self.free.push(id.slot);
        }
        true
    }
}
