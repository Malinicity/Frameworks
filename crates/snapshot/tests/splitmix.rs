//! The generator is SplitMix64: what a save holds gives the same numbers in every build.

use snapshot::splitmix::{STEP, after, next};

#[test]
fn a_state_gives_the_outputs_of_the_reference_generator() {
    let mut state = 0;
    let drawn = [(); 4].map(|()| next(&mut state));
    let reference = [
        0xe220_a839_7b1d_cdaf,
        0x6e78_9e6a_a1b9_65f4,
        0x06c4_5d18_8009_454f,
        0xf88b_b8a8_724c_81ec,
    ];
    assert_eq!(drawn, reference);
    assert_eq!(state, STEP.wrapping_mul(4));
    assert_eq!(after(0), reference[0]);
    assert_eq!(after(STEP), reference[1]);
}
