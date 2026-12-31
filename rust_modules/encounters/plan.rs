//! Rules of an encounter that need no engine.

/// The turns, in degrees from straight ahead, of `count` minions over an arc of
/// `degrees`, as Unreal's summon ability: from its left edge, one step each.
pub fn spread(count: usize, degrees: f64) -> impl Iterator<Item = f64> {
    let step = degrees / count.max(1) as f64;
    (0..count).map(move |index| step * index as f64 - degrees / 2.0)
}

/// The index of `count` a draw from 0 to 1 picks.
pub fn pick(draw: f64, count: usize) -> usize {
    ((draw * count as f64) as usize).min(count.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spread_starts_at_the_left_edge() {
        assert_eq!(spread(3, 90.0).collect::<Vec<_>>(), [-45.0, -15.0, 15.0]);
        assert_eq!((pick(0.0, 2), pick(0.6, 2), pick(1.0, 2)), (0, 1, 1));
    }
}
