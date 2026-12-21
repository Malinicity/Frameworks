//! Expected values are the ones the original's tests assert.

use super::fixture::{ATTACK, term};
use gas_core::attributes::{
    AggregateError, AggregatorPolicy, Contribution, ModifierOp, Profile, aggregate, stack_scaled,
};

use AggregatorPolicy::{All, MostNegative, MostPositive};
use ModifierOp::{
    Add, AddFinal, Divide, DivideAdditive, Multiply, MultiplyAdditive, MultiplyCompound, Override,
};
use Profile::{ChannelFolded, Native};

const LAST: u8 = 9;

type Written = &'static [(ModifierOp, f64, u8)];
/// A base, its terms and the value they compose.
type Row = (f64, Written, f64);

/// One application per term, the modifiers numbered as written.
fn terms(written: &[(ModifierOp, f64, u8)]) -> Vec<Contribution> {
    written
        .iter()
        .zip(0_u32..)
        .map(|(&(op, magnitude, channel), index)| Contribution {
            channel,
            modifier_index: index,
            ..term(ATTACK, op, magnitude, u64::from(index))
        })
        .collect()
}

fn folded(
    base: f64,
    written: &[(ModifierOp, f64, u8)],
    policy: AggregatorPolicy,
    profile: Profile,
) -> Result<f64, AggregateError> {
    aggregate(base, &terms(written), policy, profile, LAST).map(|made| made.value)
}

#[test]
fn native_aggregate_matches_original_table() {
    let table: [Row; 7] = [
        (10.0, &[(Add, 5.0, 0), (Add, 2.0, 0)], 17.0),
        (10.0, &[(Multiply, 1.5, 0), (Multiply, 1.5, 0)], 22.5),
        (10.0, &[(Add, 10.0, 0), (Multiply, 2.0, 0)], 40.0),
        (10.0, &[(Multiply, 2.0, 0), (Add, 10.0, 0)], 40.0),
        (100.0, &[(Divide, 2.0, 0), (Divide, 5.0, 0)], 10.0),
        // Channels mean nothing natively.
        (10.0, &[(Add, 5.0, 3), (Multiply, 2.0, 7)], 30.0),
        (10.0, &[], 10.0),
    ];
    for (base, written, expected) in table {
        assert_eq!(
            folded(base, written, All, Native),
            Ok(expected),
            "{written:?}"
        );
    }
    for op in [MultiplyAdditive, DivideAdditive, MultiplyCompound, AddFinal] {
        assert_eq!(
            folded(1.0, &[(op, 1.0, 0)], All, Native),
            Err(AggregateError::InvalidOperation),
            "{op:?} belongs to the channel profile"
        );
    }
}

#[test]
fn channel_folded_matches_original_table() {
    let table: [(Written, f64); 10] = [
        (&[(Add, 10.0, 0), (Add, 10.0, 0)], 120.0),
        (
            &[(MultiplyAdditive, 1.5, 0), (MultiplyAdditive, 1.5, 0)],
            200.0,
        ),
        (&[(DivideAdditive, 1.5, 0), (DivideAdditive, 1.5, 0)], 50.0),
        (
            &[(MultiplyCompound, 1.5, 0), (MultiplyCompound, 1.5, 0)],
            225.0,
        ),
        (&[(AddFinal, 10.0, 0), (AddFinal, 10.0, 0)], 120.0),
        (
            &[
                (Add, 100.0, 0),
                (MultiplyAdditive, 2.0, 0),
                (AddFinal, 100.0, 0),
            ],
            500.0,
        ),
        (
            &[(MultiplyAdditive, 1.5, 0), (MultiplyAdditive, 1.5, 1)],
            225.0,
        ),
        // The old names fold additively.
        (&[(Multiply, 1.5, 0), (Multiply, 1.5, 0)], 200.0),
        (&[(Divide, 1.5, 0), (Divide, 1.5, 0)], 50.0),
        // A channel past the last one is not evaluated.
        (&[(Add, 10.0, 10)], 100.0),
    ];
    for (written, expected) in table {
        assert_eq!(
            folded(100.0, written, All, ChannelFolded),
            Ok(expected),
            "{written:?}"
        );
    }
}

#[test]
fn a_channel_folded_reading_stops_at_the_asked_channel() {
    let written = terms(&[(Add, 10.0, 0), (Add, 1000.0, 3)]);
    let read =
        |through| aggregate(100.0, &written, All, ChannelFolded, through).map(|made| made.value);
    assert_eq!(read(1), Ok(110.0));
    assert_eq!(read(LAST), Ok(1110.0));
    assert_eq!(read(u8::MAX), Ok(1110.0));
}

#[test]
fn override_winner_per_profile() {
    let written = terms(&[(Override, 10.0, 0), (Override, 20.0, 0)]);
    let winner = |profile| {
        aggregate(100.0, &written, All, profile, LAST)
            .map(|made| (made.value, made.winner.map(|winner| winner.application)))
    };
    assert_eq!(winner(Native), Ok((20.0, Some(1))), "the last applied");
    assert_eq!(
        winner(ChannelFolded),
        Ok((10.0, Some(0))),
        "the first eligible"
    );
    // Within one application the modifier index decides the same way.
    let mut one = written.clone();
    for each in &mut one {
        each.application = 4;
    }
    let value = |profile| aggregate(100.0, &one, All, profile, LAST).map(|made| made.value);
    assert_eq!((value(Native), value(ChannelFolded)), (Ok(20.0), Ok(10.0)));
    // A later channel overrides an earlier one.
    let channels = [(Override, 10.0, 0), (Override, 20.0, 1)];
    assert_eq!(folded(100.0, &channels, All, ChannelFolded), Ok(20.0));
}

#[test]
fn selective_policy_keeps_overrides() {
    let adds = [
        (Add, -30.0, 0),
        (Add, -10.0, 0),
        (Add, 20.0, 0),
        (Add, 5.0, 0),
    ];
    for (policy, expected) in [(All, 85.0), (MostNegative, 70.0), (MostPositive, 120.0)] {
        for profile in [Native, ChannelFolded] {
            assert_eq!(
                folded(100.0, &adds, policy, profile),
                Ok(expected),
                "{policy:?}"
            );
        }
    }
    let two_kinds = [(Add, -30.0, 0), (Multiply, 0.5, 0)];
    assert_eq!(folded(100.0, &two_kinds, MostNegative, Native), Ok(35.0));
    let overridden = [(Add, -30.0, 0), (Override, 7.0, 0), (Add, -10.0, 0)];
    assert_eq!(folded(100.0, &overridden, MostNegative, Native), Ok(7.0));
    // Each channel chooses for itself.
    let split = [(Add, -30.0, 0), (Add, -10.0, 0), (Add, -5.0, 1)];
    assert_eq!(folded(100.0, &split, MostNegative, ChannelFolded), Ok(65.0));
}

#[test]
fn division_by_zero_and_non_finite_refused() {
    let zero = [(Add, 10.0, 0), (Divide, 0.0, 0)];
    for profile in [Native, ChannelFolded] {
        assert_eq!(
            folded(100.0, &zero, All, profile),
            Err(AggregateError::DivisionByZero)
        );
    }
    // Two divisors that add up to nothing.
    let cancelled = [(DivideAdditive, 0.5, 0), (DivideAdditive, 0.5, 0)];
    assert_eq!(
        folded(1.0, &cancelled, All, ChannelFolded),
        Err(AggregateError::DivisionByZero)
    );
    assert_eq!(
        folded(f64::INFINITY, &[], All, Native),
        Err(AggregateError::NonFinite)
    );
    let overflow = [(Multiply, f64::MAX, 0), (Multiply, f64::MAX, 0)];
    assert_eq!(
        folded(2.0, &overflow, All, Native),
        Err(AggregateError::NonFinite)
    );
    // A selective policy that leaves the zero divisor out does not fail.
    let ignored = [(Divide, 2.0, 0), (Divide, 0.0, 0)];
    assert_eq!(folded(100.0, &ignored, MostNegative, Native), Ok(50.0));
}

#[test]
fn a_stack_scales_by_what_the_operation_means() {
    let table = [
        (Override, 30.0, Native, 30.0),
        (Add, 5.0, Native, 10.0),
        (Multiply, 1.5, Native, 3.0),
        (Multiply, 1.5, ChannelFolded, 2.0),
        (Divide, 1.5, ChannelFolded, 2.0),
        (MultiplyAdditive, 1.5, Native, 2.0),
        (DivideAdditive, 1.5, Native, 2.0),
        (MultiplyCompound, 1.5, Native, 2.25),
    ];
    for (op, magnitude, profile, expected) in table {
        assert_eq!(
            stack_scaled(magnitude, 2.0, op, profile),
            expected,
            "{op:?} {profile:?}"
        );
    }
}
