//! The chance of a conversation: the seed a game gives and how many random ways each
//! dialogue has taken. Both are part of the player's memory, so a load gives the same choices
//! the game would have made.

use crate::ids::{DialogueId, StateId};
use crate::session::Memory;

impl Memory {
    /// The number every random way of this player's conversations starts from. A game sets
    /// it once, when a new game begins.
    pub fn set_seed(&mut self, seed: u64) {
        self.seed = seed;
    }

    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// The way taken at `at` of `dialogue`, among ways of these `weights`, and counts the
    /// visit. The same seed and visits give the same way. `None`, with nothing counted, when
    /// the memory does not have the dialogue or the weights are all zero.
    pub(crate) fn pick(
        &mut self,
        dialogue: DialogueId,
        at: StateId,
        weights: &[u32],
    ) -> Option<usize> {
        let place = self.shape.iter().position(|(id, ..)| *id == dialogue)?;
        let visits = self.picks.get_mut(place)?;
        let total: u64 = weights.iter().map(|weight| u64::from(*weight)).sum();
        let drawn = [dialogue.0, at.0, *visits]
            .into_iter()
            .fold(mixed(self.seed), |held, part| mixed(held ^ u64::from(part)));
        let mut left = drawn.checked_rem(total)?;
        // The count of visits only has to differ from the last: it may go round.
        *visits = visits.wrapping_add(1);
        weights.iter().position(|weight| {
            let weight = u64::from(*weight);
            let here = left < weight;
            if !here {
                left -= weight;
            }
            here
        })
    }
}

/// SplitMix64: every bit of the input moves about half the bits of the output.
const fn mixed(value: u64) -> u64 {
    let mut held = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    held = (held ^ (held >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    held = (held ^ (held >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    held ^ (held >> 31)
}
