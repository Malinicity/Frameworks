//! An animation state machine: states that each play a clip or a blend space,
//! the one it starts in, the transitions between them with what each waits for,
//! the layers over it, the notifies and curves of their clips and the root
//! motion taken out of it. Nothing here is run; `winner` states which
//! transition a machine takes.

mod admit;
mod edit;
mod marks;
mod motion;

pub use edit::{AnimationEdit, TransitionDraft};
pub use marks::{
    AnimationCurve, AnimationNotify, CurveKey, MAX_ANIMATION_CURVES, MAX_ANIMATION_NOTIFIES,
    MAX_CURVE_KEYS, MAX_MARK_TIME,
};
pub use motion::{
    AnimationLayer, AnimationMotion, BlendAxes, BlendPoint, BlendSpace, LayerWeight,
    ParameterValue, RootMotion,
};

use super::PartId;
use crate::graph::{Float, SymbolId};

pub const MAX_ANIMATION_STATES: usize = 64;
pub const MAX_ANIMATION_TRANSITIONS: usize = 256;
pub const MAX_ANIMATION_PARAMETERS: usize = 32;
pub const MAX_ANIMATION_LAYERS: usize = 8;
pub const MAX_BLEND_POINTS: usize = 32;
/// The most tracks one layer is filtered to.
pub const MAX_FILTER_TRACKS: usize = 128;
/// The longest crossfade, in seconds.
pub const MAX_CROSSFADE: f64 = 60.0;
/// The longest path to the player or to a track, in characters.
pub const MAX_PLAYER_PATH: usize = 256;

/// States, transitions, parameters and layers are each kept in the order they
/// were made, which is that of their identities.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Animation {
    pub states: Vec<AnimationState>,
    pub transitions: Vec<AnimationTransition>,
    pub parameters: Vec<AnimationParameter>,
    /// The layers over the states, the lowest first.
    pub layers: Vec<AnimationLayer>,
    /// The notifies and curves of the clips its states and layers play.
    pub notifies: Vec<AnimationNotify>,
    pub curves: Vec<AnimationCurve>,
    pub root: RootMotion,
    /// The state it starts in.
    pub entry: PartId,
    /// The class whose instances build it, and whose variables of the same
    /// names are its parameters; none while none is chosen.
    pub class: Option<SymbolId>,
    /// The way from such an instance to the `AnimationPlayer` with the clips;
    /// empty while none is chosen.
    pub player: Box<str>,
    /// The last identity given to a part of it; none is given twice.
    pub issued: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnimationState {
    pub id: PartId,
    /// Different from those of the other states.
    pub name: Box<str>,
    pub motion: AnimationMotion,
}

/// A value the game sets: a flag or a number.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnimationParameter {
    pub id: PartId,
    pub name: Box<str>,
    pub start: ParameterValue,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnimationCondition {
    /// The clip of the state reached its end.
    AtEnd,
    /// The flag parameter is true.
    Parameter(PartId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AnimationTransition {
    pub id: PartId,
    pub from: PartId,
    pub to: PartId,
    /// Seconds of crossfade.
    pub fade: Float,
    /// Of those that could be taken, the lowest number is.
    pub priority: u8,
    pub condition: AnimationCondition,
}

/// What a machine lacks or names that is not there.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnimationFault {
    /// The state or layer lacks a clip, or points to mix.
    Clip(PartId),
    /// The transition leads from a state that is gone.
    Source(PartId),
    /// The transition leads to a state that is gone.
    Target(PartId),
    /// The transition, state or layer needs a parameter that is not chosen, is
    /// gone or is of the other kind.
    Parameter(PartId),
    /// The state or layer has a notify or curve on a clip it does not play.
    Mark(PartId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnimationError {
    Size,
    Name,
    RepeatedName,
    Entry,
    Missing,
    Transition,
    Player,
    Space,
    Layer,
    Root,
    Mark,
    Identity,
}

impl AnimationError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::Size => {
                "A state machine holds 1 to 64 states, at most 256 transitions, 32 parameters, 8 layers, 64 notifies and 32 curves; a blend space at most 32 points."
            }
            Self::Name => {
                "A state, layer or clip name has at most 64 characters, without control characters; a state name is not empty and has no . : @ / \" %, a layer name is not empty, and a parameter, notify or curve is named as an identifier."
            }
            Self::RepeatedName => "Another state, layer or parameter of the machine has that name.",
            Self::Entry => {
                "A machine starts in one of its states. Choose another before deleting this one."
            }
            Self::Missing => {
                "That part is not in the machine, or is a parameter of the other kind."
            }
            Self::Transition => {
                "A transition joins two different states and crossfades for 0 to 60 seconds."
            }
            Self::Player => {
                "The path to the AnimationPlayer has at most 256 characters, without control characters."
            }
            Self::Space => {
                "The points of a blend space are at different places, those of one axis are on it, and two axes take two parameters."
            }
            Self::Layer => {
                "A layer weighs 0 to 1 and names at most 128 different tracks of at most 256 characters."
            }
            Self::Root => {
                "The root motion track has at most 256 characters, and its variables are named as identifiers."
            }
            Self::Mark => {
                "A notify or curve is on a state or layer, at 0 to 3600 seconds; a curve has 1 to 32 keys at rising times."
            }
            Self::Identity => {
                "The parts of the machine cannot be told apart: identities ran out, repeat or are out of order."
            }
        }
    }
}

impl Default for Animation {
    /// A machine of one state, which it starts in.
    fn default() -> Self {
        let idle = AnimationState {
            id: PartId(1),
            name: "Idle".into(),
            motion: AnimationMotion::Clip("".into()),
        };
        Self {
            entry: idle.id,
            class: None,
            player: "".into(),
            states: vec![idle],
            transitions: Vec::new(),
            parameters: Vec::new(),
            layers: Vec::new(),
            notifies: Vec::new(),
            curves: Vec::new(),
            root: RootMotion::default(),
            issued: 1,
        }
    }
}

impl Animation {
    pub fn state(&self, id: PartId) -> Option<&AnimationState> {
        self.states.iter().find(|held| held.id == id)
    }

    pub fn transition(&self, id: PartId) -> Option<&AnimationTransition> {
        self.transitions.iter().find(|held| held.id == id)
    }

    pub fn parameter(&self, id: PartId) -> Option<&AnimationParameter> {
        self.parameters.iter().find(|held| held.id == id)
    }

    pub fn layer(&self, id: PartId) -> Option<&AnimationLayer> {
        self.layers.iter().find(|held| held.id == id)
    }

    /// Whether it uses a blend space, a number parameter, a layer or root
    /// motion, which documents of an older schema cannot say.
    pub fn is_mixed(&self) -> bool {
        let number = |held: &AnimationParameter| matches!(held.start, ParameterValue::Number(_));
        !self.layers.is_empty()
            || self.root != RootMotion::default()
            || self.parameters.iter().any(number)
            || self.states.iter().any(|held| held.motion.space().is_some())
    }

    /// What the state or layer `id` plays.
    pub fn motion(&self, id: PartId) -> Option<&AnimationMotion> {
        let state = self.state(id).map(|held| &held.motion);
        state.or_else(|| self.layer(id).map(|held| &held.motion))
    }

    /// The transition a machine in `from` takes, given the flags that are true
    /// and whether its clip has ended: of those whose condition holds and that
    /// lead to a state, the one with the lowest priority number, and of those
    /// with the same, the one made first.
    pub fn winner(
        &self,
        from: PartId,
        holds: impl Fn(PartId) -> bool,
        ended: bool,
    ) -> Option<&AnimationTransition> {
        let ready = |condition| match condition {
            AnimationCondition::AtEnd => ended,
            AnimationCondition::Parameter(id) => self.is_parameter(id, false) && holds(id),
        };
        self.transitions
            .iter()
            .filter(|held| held.from == from && self.state(held.to).is_some())
            .filter(|held| ready(held.condition))
            .min_by_key(|held| (held.priority, held.id))
    }

    /// Its states without something to play, what its transitions name that is
    /// gone, what its blend spaces and layers lack, then the marks of clips
    /// that are not played.
    pub fn faults(&self) -> Vec<AnimationFault> {
        let silent = self.states.iter().filter(|held| held.motion.is_silent());
        let mut found: Vec<_> = silent.map(|held| AnimationFault::Clip(held.id)).collect();
        for held in &self.transitions {
            if self.state(held.from).is_none() {
                found.push(AnimationFault::Source(held.id));
            }
            if self.state(held.to).is_none() {
                found.push(AnimationFault::Target(held.id));
            }
            if let AnimationCondition::Parameter(id) = held.condition
                && !self.is_parameter(id, false)
            {
                found.push(AnimationFault::Parameter(held.id));
            }
        }
        for held in &self.states {
            if self.is_unplaced(&held.motion) {
                found.push(AnimationFault::Parameter(held.id));
            }
        }
        for held in &self.layers {
            if held.motion.is_silent() {
                found.push(AnimationFault::Clip(held.id));
            }
            let gone = held.numbers().any(|id| !self.is_parameter(id, true));
            if gone || self.is_unplaced(&held.motion) {
                found.push(AnimationFault::Parameter(held.id));
            }
        }
        found.extend(self.adrift().into_iter().map(AnimationFault::Mark));
        found
    }

    /// Whether `motion` is a blend space with an axis no number parameter moves.
    fn is_unplaced(&self, motion: &AnimationMotion) -> bool {
        motion.space().is_some_and(|space| {
            let mut named = space.axes.parameters().into_iter().flatten();
            space.axes.is_open() || named.any(|id| !self.is_parameter(id, true))
        })
    }
}
