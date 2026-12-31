//! SplitMix64, the one generator of the chance that repeats: the cores draw with it, and a
//! generated game compiles this file as a module of its own, so it has it when it links no
//! core. A sequence is one number, which its owner seeds, saves and puts back.

/// What a state moves on by at each draw.
pub const STEP: u64 = 0x9e37_79b9_7f4a_7c15;

/// Move `state` on one step and give the number it makes there.
pub const fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(STEP);
    let mixed = (*state ^ (*state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^ (mixed >> 31)
}

/// The number that follows `seed`, for a draw that keeps no state.
pub const fn after(mut seed: u64) -> u64 {
    next(&mut seed)
}
