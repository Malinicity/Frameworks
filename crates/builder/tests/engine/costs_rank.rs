//! The rank of a percentile, by nearest rank: the criterion of the editor's iteration timings.
//! The running game that measures includes this file as well.

/// Where `percent` of `count` ordered samples stands. None for no samples, or for a percentage
/// outside 1 to 100.
pub(crate) fn rank(count: usize, percent: usize) -> Option<usize> {
    if !(1..=100).contains(&percent) {
        return None;
    }
    count.checked_mul(percent)?.div_ceil(100).checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::rank;

    #[test]
    fn percentiles_stand_at_the_nearest_rank() {
        for (count, median, tail) in [
            (0, None, None),
            (1, Some(0), Some(0)),
            (20, Some(9), Some(18)),
            (60, Some(29), Some(56)),
            (100, Some(49), Some(94)),
            (2_000, Some(999), Some(1_899)),
        ] {
            assert_eq!(
                (rank(count, 50), rank(count, 95)),
                (median, tail),
                "{count}"
            );
        }
        assert_eq!((rank(100, 0), rank(100, 101)), (None, None));
    }
}
