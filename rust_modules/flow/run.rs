//! The run being played: what a save holds besides the GAS record. The session
//! owns the one value of it.

use crate::modules::domain_ids::EncounterId;
use crate::modules::loadout::Slots;

#[derive(Clone, Debug)]
pub struct Run {
    /// The save slot being played, from 1.
    pub slot: i64,
    /// What the player equipped; ranks, level and experience live in GAS.
    pub slots: Slots,
    pub cleared: Vec<EncounterId>,
    /// The checkpoints reached, whose glow a loaded sector shows again.
    pub lit: Vec<String>,
}

impl Run {
    pub fn new(slot: i64, slots: Slots) -> Self {
        Self {
            slot,
            slots,
            cleared: Vec::new(),
            lit: Vec::new(),
        }
    }

    /// The spell row in the active slot `index`, from 0.
    pub fn active_slot(&self, index: usize) -> Option<&str> {
        self.slots.active.get(index)?.as_deref()
    }

    /// The passive `Spell` row in the passive slot `index`, from 0.
    pub fn passive_slot(&self, index: usize) -> Option<&str> {
        self.slots.passive.get(index)?.as_deref()
    }

    pub fn finished(&self) -> bool {
        EncounterId::all().all(|id| self.is_cleared(id))
    }

    pub fn is_cleared(&self, encounter: EncounterId) -> bool {
        self.cleared.contains(&encounter)
    }

    pub fn clear(&mut self, encounter: EncounterId) {
        if !self.is_cleared(encounter) {
            self.cleared.push(encounter);
        }
    }
}
