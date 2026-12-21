//! Entities live in numbered slots; a generation tells two tenants apart.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntityId {
    slot: u32,
    generation: u32,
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
}

impl EntitySlots {
    pub fn with_capacity(capacity: u32) -> Self {
        Self {
            slots: Vec::with_capacity(capacity as usize),
            free: Vec::with_capacity(capacity as usize),
            capacity,
        }
    }

    pub fn allocate(&mut self) -> Option<EntityId> {
        if let Some(slot) = self.free.pop() {
            let entry = self.slots.get_mut(slot as usize)?;
            entry.live = true;
            let generation = entry.generation;
            return Some(EntityId { slot, generation });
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
        })
    }

    pub fn contains(&self, id: EntityId) -> bool {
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
