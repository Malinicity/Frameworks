//! What is keyed over a clip that a state or layer plays: the notifies, each a
//! named event at a time of the clip, and the curves, each a named number with
//! keys over it.
//!
//! A mark belongs to a state or layer and to one of the clips it plays, so that
//! each point of a blend space has its own. It goes with its state or layer.

use super::{Animation, AnimationError, AnimationMotion, PartId};
use crate::graph::Float;
use crate::semantic::content::widget::is_short;
use crate::semantic::valid_identifier;
use std::collections::BTreeSet;

pub const MAX_ANIMATION_NOTIFIES: usize = 64;
pub const MAX_ANIMATION_CURVES: usize = 32;
pub const MAX_CURVE_KEYS: usize = 32;
/// The latest time of a clip that can be keyed, in seconds.
pub const MAX_MARK_TIME: f64 = 3600.0;

/// An event told each time the clip passes `time` while it plays.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnimationNotify {
    pub id: PartId,
    /// The state or layer.
    pub part: PartId,
    pub clip: Box<str>,
    /// Seconds from the start of the clip.
    pub time: Float,
    /// The signal of the class that is emitted.
    pub name: Box<str>,
}

/// A number that follows its keys over the clip.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnimationCurve {
    pub id: PartId,
    /// The state or layer.
    pub part: PartId,
    pub clip: Box<str>,
    /// The float variable of the class that is given the blended value.
    pub name: Box<str>,
    /// In the order of their times, none twice.
    pub keys: Vec<CurveKey>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CurveKey {
    /// Seconds from the start of the clip.
    pub time: Float,
    pub value: Float,
}

fn is_time(time: Float) -> bool {
    (0.0..=MAX_MARK_TIME).contains(&time.get())
}

fn is_keyed(keys: &[CurveKey]) -> bool {
    let times = || keys.iter().map(|key| key.time.get());
    !keys.is_empty()
        && keys.len() <= MAX_CURVE_KEYS
        && keys.iter().all(|key| is_time(key.time))
        && times().zip(times().skip(1)).all(|(held, next)| held < next)
}

/// The clips that `motion` names, each once.
fn played(motion: &AnimationMotion) -> BTreeSet<&str> {
    motion.clips().filter(|clip| !clip.is_empty()).collect()
}

/// The clip that was replaced and the one in its place, when a change of what
/// a part plays replaced exactly one.
pub(super) fn renamed(
    before: &AnimationMotion,
    after: &AnimationMotion,
) -> Option<(Box<str>, Box<str>)> {
    let (before, after) = (played(before), played(after));
    let mut gone = before.difference(&after);
    let mut new = after.difference(&before);
    let found = (gone.next()?, new.next()?);
    let single = gone.next().is_none() && new.next().is_none();
    single.then(|| ((*found.0).into(), (*found.1).into()))
}

impl Animation {
    pub fn notify(&self, id: PartId) -> Option<&AnimationNotify> {
        self.notifies.iter().find(|held| held.id == id)
    }

    pub fn curve(&self, id: PartId) -> Option<&AnimationCurve> {
        self.curves.iter().find(|held| held.id == id)
    }

    /// Whether the state or layer `part` plays the clip `clip`.
    pub fn plays(&self, part: PartId, clip: &str) -> bool {
        let motion = self.motion(part);
        !clip.is_empty() && motion.is_some_and(|held| held.clips().any(|held| held == clip))
    }

    /// The states and layers with a notify or curve on a clip that they no
    /// longer play.
    pub(super) fn adrift(&self) -> Vec<PartId> {
        let notifies = self.notifies.iter();
        let notifies = notifies.map(|held| (held.part, &held.clip));
        let curves = self.curves.iter().map(|held| (held.part, &held.clip));
        let gone = notifies.chain(curves);
        let gone = gone.filter(|(part, clip)| !self.plays(*part, clip));
        let mut found: Vec<PartId> = Vec::new();
        for (part, _) in gone {
            if !found.contains(&part) {
                found.push(part);
            }
        }
        found
    }

    /// Keep the marks of `part` on the clip that took the place of theirs.
    pub(super) fn follow(&mut self, part: PartId, (from, to): (Box<str>, Box<str>)) {
        let notifies = self.notifies.iter_mut();
        let notifies = notifies.map(|held| (held.part, &mut held.clip));
        let curves = self.curves.iter_mut();
        let curves = curves.map(|held| (held.part, &mut held.clip));
        for (of, clip) in notifies.chain(curves) {
            if of == part && *clip == from {
                clip.clone_from(&to);
            }
        }
    }

    /// Take the marks of a state or layer that is deleted with it.
    pub(super) fn unmark(&mut self, part: PartId) {
        self.notifies.retain(|held| held.part != part);
        self.curves.retain(|held| held.part != part);
    }

    pub(super) fn admit_marks(&self) -> Result<(), AnimationError> {
        if self.notifies.len() > MAX_ANIMATION_NOTIFIES || self.curves.len() > MAX_ANIMATION_CURVES
        {
            return Err(AnimationError::Size);
        }
        for held in &self.notifies {
            if !valid_identifier(&held.name) || !is_short(&held.clip) {
                return Err(AnimationError::Name);
            }
            if !is_time(held.time) || self.motion(held.part).is_none() {
                return Err(AnimationError::Mark);
            }
        }
        let mut keyed = BTreeSet::new();
        for held in &self.curves {
            if !valid_identifier(&held.name) || !is_short(&held.clip) {
                return Err(AnimationError::Name);
            }
            if !keyed.insert((held.part, &*held.clip, &*held.name)) {
                return Err(AnimationError::RepeatedName);
            }
            if !is_keyed(&held.keys) || self.motion(held.part).is_none() {
                return Err(AnimationError::Mark);
            }
        }
        Ok(())
    }
}
