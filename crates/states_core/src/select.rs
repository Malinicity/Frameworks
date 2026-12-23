//! What a rule can read while it chooses.

use crate::level::Status;
use crate::tree::{Move, Tree};

/// The step of the seed and the two multipliers of the SplitMix64 mixer.
pub(crate) const STEP: u64 = 0x9e37_79b9_7f4a_7c15;
const FIRST: u64 = 0xbf58_476d_1ce4_e5b9;
const SECOND: u64 = 0x94d0_49bb_1331_11eb;

/// The instance as a rule sees it. Nothing here changes it: the seed a draw
/// advances is kept only when the choice is committed.
pub struct Selection<'a, T: Tree> {
    pub(crate) active: &'static [T::State],
    pub(crate) elapsed: &'a [f64],
    pub(crate) outcomes: &'a [Status<T::Failure>],
    pub(crate) event: Option<T::Event>,
    pub(crate) seed: u64,
}

impl<T: Tree> Selection<'_, T> {
    pub fn leaf(&self) -> Option<T::State> {
        self.active.last().copied()
    }

    /// Seconds the level at `depth` has been active, none for a level that is
    /// not.
    pub fn elapsed(&self, depth: usize) -> f64 {
        match self.elapsed.get(depth) {
            Some(seconds) if depth < self.active.len() => *seconds,
            _ => 0.0,
        }
    }

    /// The event being examined by this tick.
    pub fn event(&self) -> Option<T::Event> {
        self.event
    }

    /// What the level at `depth` came to in the last pass of its tasks.
    pub fn outcome(&self, depth: usize) -> Status<T::Failure> {
        match self.outcomes.get(depth) {
            Some(outcome) if depth < self.active.len() => *outcome,
            _ => Status::Running,
        }
    }

    /// Go to the state at `target` of the path `to`. Nothing when that state
    /// is active already.
    pub fn go(&self, to: &'static [T::State], target: usize) -> Option<Move<T::State>> {
        let held = self.active.get(..=target);
        if held.is_some() && held == to.get(..=target) {
            return None;
        }
        Some(Self::toward(to, target, self.shared(to)))
    }

    /// Like [`go`](Self::go), but an active target is left and entered again.
    pub fn again(&self, to: &'static [T::State], target: usize) -> Option<Move<T::State>> {
        Some(Self::toward(to, target, self.shared(to).min(target)))
    }

    /// Draw an index by its weight. Nothing when no weight is above zero.
    pub fn draw(&mut self, weights: &[u32]) -> Option<usize> {
        let total = weights
            .iter()
            .try_fold(0u64, |sum, weight| sum.checked_add(u64::from(*weight)))?;
        if total == 0 {
            return None;
        }
        self.seed = self.seed.wrapping_add(STEP);
        let mut left = mix(self.seed) % total;
        weights.iter().position(|weight| {
            let rest = left.checked_sub(u64::from(*weight));
            if let Some(rest) = rest {
                left = rest;
            }
            rest.is_none()
        })
    }

    /// Draw one of the paths that can be entered, by their weights. Nothing when
    /// none of them weighs anything.
    pub fn weighted<P: Copy>(&mut self, paths: &[Option<P>], weights: &[u32]) -> Option<P> {
        let eligible = || {
            let weighed = paths.iter().zip(weights);
            weighed.filter_map(|(path, weight)| Some(((*path)?, u64::from(*weight))))
        };
        let total = eligible().try_fold(0u64, |sum, (_, weight)| sum.checked_add(weight))?;
        if total == 0 {
            return None;
        }
        self.seed = self.seed.wrapping_add(STEP);
        let mut left = mix(self.seed) % total;
        for (path, weight) in eligible() {
            match left.checked_sub(weight) {
                Some(rest) => left = rest,
                None => return Some(path),
            }
        }
        None
    }

    /// How many levels `to` has in common with the active path, from the root.
    fn shared(&self, to: &[T::State]) -> usize {
        let pairs = self.active.iter().zip(to);
        pairs.take_while(|(held, wanted)| held == wanted).count()
    }

    fn toward(to: &'static [T::State], target: usize, keep: usize) -> Move<T::State> {
        Move {
            to,
            target,
            keep,
            by_event: false,
        }
    }
}

pub(crate) fn mix(seed: u64) -> u64 {
    let first = (seed ^ (seed >> 30)).wrapping_mul(FIRST);
    let second = (first ^ (first >> 27)).wrapping_mul(SECOND);
    second ^ (second >> 31)
}

/// The index of the highest score, the first of equals. Nothing when a score is
/// not finite or there is none.
pub fn highest(scores: &[f64]) -> Option<usize> {
    if scores.iter().any(|score| !score.is_finite()) {
        return None;
    }
    let mut best: Option<(usize, f64)> = None;
    for (index, score) in scores.iter().enumerate() {
        if best.is_none_or(|(_, top)| *score > top) {
            best = Some((index, *score));
        }
    }
    best.map(|(index, _)| index)
}

/// The path with the highest score among those that can be entered, the first
/// of equals. Nothing when a score of one of them is not finite.
pub fn best<P: Copy>(paths: &[Option<P>], scores: &[f64]) -> Option<P> {
    let mut best: Option<(P, f64)> = None;
    for (path, score) in paths.iter().zip(scores) {
        let Some(path) = path else {
            continue;
        };
        if !score.is_finite() {
            return None;
        }
        if best.is_none_or(|(_, top)| *score > top) {
            best = Some((*path, *score));
        }
    }
    best.map(|(path, _)| path)
}
