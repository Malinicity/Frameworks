//! Numeric and text rules of the engine the original ran on, Godot 4.8.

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
}
