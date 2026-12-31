//! Numeric and text rules of the engine the original ran on, Godot 4.8.

use snapshot::splitmix;

/// `CMP_EPSILON` of the engine.
const EPSILON: f64 = 0.000_01;

pub fn is_zero_approx(value: f64) -> bool {
    value.abs() < EPSILON
}

/// The tolerance is relative to the left value and never below the epsilon.
pub fn is_equal_approx(left: f64, right: f64) -> bool {
    left == right || (left - right).abs() < (EPSILON * left.abs()).max(EPSILON)
}

/// `String.hash` of the engine: djb2 over the characters.
pub fn string_hash(text: &str) -> u32 {
    text.chars().fold(5381_u32, |hash, character| {
        hash.wrapping_mul(33).wrapping_add(u32::from(character))
    })
}

/// Where chance comes from, so that a run can be repeated.
pub trait RandomSource {
    /// A value from 0 to 1, as the engine's `randf`.
    fn randf(&mut self) -> f32;

    /// The stream behind the source, for one whose place a game can read, keep and put back.
    fn stream(&mut self) -> Option<&mut RandomStream> {
        None
    }
}

/// A sequence of draws that repeats: SplitMix64. One number, its state, says where it is: a
/// seed is the state it starts from, and a state read and set again goes on with the same draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RandomStream {
    state: u64,
}

impl RandomStream {
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    #[must_use]
    pub const fn state(&self) -> u64 {
        self.state
    }

    pub const fn set_state(&mut self, state: u64) {
        self.state = state;
    }

    /// A whole number between `from` and `to`, both included and in either order,
    /// every one equally likely; as the engine's `randi_range`.
    pub fn randi_range(&mut self, from: i64, to: i64) -> i64 {
        let (low, high) = (from.min(to), from.max(to));
        // How many numbers that is; 0 when it is every one of them.
        let span = high.wrapping_sub(low).cast_unsigned().wrapping_add(1);
        if span == 0 {
            return splitmix::next(&mut self.state).cast_signed();
        }
        // The first draws of the last round would favour the low numbers: drawn again.
        let skipped = span.wrapping_neg() % span;
        loop {
            let drawn = splitmix::next(&mut self.state);
            if drawn >= skipped {
                return low.wrapping_add_unsigned(drawn % span);
            }
        }
    }
}

impl RandomSource for RandomStream {
    /// From 0 up to, never reaching, 1: the top 24 bits of the next output.
    fn randf(&mut self) -> f32 {
        (splitmix::next(&mut self.state) >> 40) as f32 / 16_777_216.0
    }

    fn stream(&mut self) -> Option<&mut RandomStream> {
        Some(self)
    }
}
