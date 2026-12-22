//! What the measured samples of each stage are reduced to.

use super::Attempt;
use crate::studio::build::timing::Timed;
use std::collections::BTreeMap;

/// The value at `percent` by nearest rank.
fn percentile(sorted: &[u128], percent: usize) -> Option<u128> {
    let rank = (sorted.len() * percent).div_ceil(100);
    sorted.get(rank.checked_sub(1)?).copied()
}

/// p50 and p95 of every stage, in milliseconds, with how many samples had it
/// and how many reused a generation.
pub(super) fn summary(attempts: &[Attempt]) -> String {
    let mut stages: BTreeMap<&str, Vec<u128>> = BTreeMap::new();
    for attempt in attempts {
        for (stage, value) in attempt {
            stages.entry(stage).or_default().extend(*value);
        }
    }
    let compiled = attempts
        .iter()
        .filter(|held| held.get(Timed::Cargo.name()).copied().flatten().is_some())
        .count();
    let mut out = [
        "  n ",
        &attempts.len().to_string(),
        ", built by Cargo ",
        &compiled.to_string(),
        "\n",
    ]
    .concat();
    for (stage, mut values) in stages {
        values.sort_unstable();
        let milliseconds = |percent| {
            percentile(&values, percent)
                .map_or_else(|| String::from("N/A"), |value| (value / 1_000).to_string())
        };
        out.push_str(
            &[
                "  ",
                stage,
                " p50 ",
                &milliseconds(50),
                " ms, p95 ",
                &milliseconds(95),
                " ms\n",
            ]
            .concat(),
        );
    }
    out
}
#[test]
fn percentiles_are_taken_by_nearest_rank() {
    let twenty: Vec<u128> = (1..=20).collect();
    assert_eq!(percentile(&twenty, 50), Some(10));
    assert_eq!(percentile(&twenty, 95), Some(19));
    assert_eq!(percentile(&[7, 9, 11, 13, 15], 95), Some(15));
    assert_eq!(percentile(&[], 50), None);
}
