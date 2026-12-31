//! An animation state machine: states that each play a clip or a blend space,
//! each at a speed of its own, as may the whole machine, the aliases that stand for several of them, the one it starts in, the
//! transitions between them with what each waits for, the layers over it, the
//! notifies and curves of their clips and the root motion taken out of it.
//! Nothing here is run; `winner` states which transition a machine takes.

mod admit;
mod edit;
mod marks;
mod motion;
mod rules;
mod transition;

pub use edit::AnimationEdit;
pub use marks::{
    AnimationCurve, AnimationNotify, CurveKey, MAX_ANIMATION_CURVES, MAX_ANIMATION_NOTIFIES,
    MAX_CURVE_KEYS, MAX_MARK_TIME,
};
pub use motion::{
    AnimationLayer, AnimationMotion, BlendAxes, BlendAxis, BlendPoint, BlendSpace, BlendSync,
    LayerWeight, MAX_GRID_DIVISIONS, ParameterValue, RootMotion, StateAlias,
};
pub use rules::{AnimationCondition, Comparison, transition_sources};
pub use transition::TransitionDraft;

use super::{Clock, PartId};
use crate::graph::{Float, SymbolId};
use std::collections::BTreeSet;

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
    /// The step of the engine that moves it: physics for notifies that must
    /// arrive in the same step in every run.
    pub clock: Clock,
    /// The number parameter that says how fast the whole machine plays, layers
    /// too; none for its clips' own speed.
    pub speed_parameter: Option<PartId>,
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
    /// How fast it plays what it plays: 1 as it is, 0 still, below 0 backwards,
    /// from the end of its clip to the start; that of an alias is 1.
    pub speed: Float,
    /// The number parameter that multiplies `speed` at each step, if any. A
    /// value below zero turns the way it plays around where it is.
    pub speed_parameter: Option<PartId>,
    /// An instance whose player lacks a clip of it has the machine without
    /// this state and the transitions that touch it. Never the entry.
    pub optional: bool,
}

impl AnimationState {
    /// A state that plays `motion` at its own speed.
    pub const fn new(id: PartId, name: Box<str>, motion: AnimationMotion) -> Self {
        Self {
            id,
            name,
            motion,
            speed: Float::ONE,
            speed_parameter: None,
            optional: false,
        }
    }

    /// Whether it says how fast it plays.
    pub fn is_paced(&self) -> bool {
        self.speed != Float::ONE || self.speed_parameter.is_some()
    }

    /// Whether its own speed plays its clips from their end to their start.
    pub fn is_reversed(&self) -> bool {
        self.speed.get() < 0.0
    }
}

/// A value the game sets: a flag or a number.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnimationParameter {
    pub id: PartId,
    pub name: Box<str>,
    pub start: ParameterValue,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnimationTransition {
    pub id: PartId,
    pub from: PartId,
    pub to: PartId,
    /// Seconds of crossfade.
    pub fade: Float,
    /// Of those that could be taken, the lowest number is.
    pub priority: u8,
    /// What it waits for, all of it, each thing once and at least one.
    pub when: Vec<AnimationCondition>,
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
    /// The transition leads from an alias that stands for no state it could
    /// leave.
    Nowhere(PartId),
    /// The transition joins two states that one made before it joins: the
    /// engine keeps one.
    Repeated(PartId),
    /// The speed parameter of the whole machine is gone or is a flag.
    Pace,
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
    Alias,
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
                "A machine starts in one of its states, which is not optional. Choose another before deleting this one or making it optional."
            }
            Self::Missing => {
                "That part is not in the machine, or is a parameter of the other kind."
            }
            Self::Transition => {
                "A transition joins two different states, waits for 1 to 8 different things and crossfades for 0 to 60 seconds."
            }
            Self::Player => {
                "The path to the AnimationPlayer has at most 256 characters, without control characters."
            }
            Self::Space => {
                "The points of a blend space are at different places, those of one axis are on it, two axes take two parameters, a grid has a minimum below its maximum and 1 to 1024 divisions, and smoothing lasts 0 to 60 seconds."
            }
            Self::Layer => {
                "A layer weighs 0 to 1 and names at most 128 different tracks and 128 different branches, each at most 256 characters, a branch as skeleton:bone."
            }
            Self::Root => {
                "The root motion track has at most 256 characters, and its variables are named as identifiers."
            }
            Self::Mark => {
                "A notify or curve is on a state or layer, at 0 to 3600 seconds; a curve has 1 to 32 keys at rising times."
            }
            Self::Alias => {
                "An alias plays nothing and stands for states of the machine, each once: transitions leave from it, none leads to it, and the machine does not start in it."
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
        let clip = AnimationMotion::Clip("".into());
        let idle = AnimationState::new(PartId(1), "Idle".into(), clip);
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
            clock: Clock::Idle,
            speed_parameter: None,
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

    /// Its states without something to play, what its transitions name that is
    /// gone or cross, what its blend spaces and layers lack, then the marks of
    /// clips that are not played.
    pub fn faults(&self) -> Vec<AnimationFault> {
        let silent = self.states.iter().filter(|held| held.motion.is_silent());
        let mut found: Vec<_> = silent.map(|held| AnimationFault::Clip(held.id)).collect();
        let mut joined = BTreeSet::new();
        for held in &self.transitions {
            let source = self.state(held.from);
            if source.is_none() {
                found.push(AnimationFault::Source(held.id));
            }
            let led = self.state(held.to).is_some();
            if !led {
                found.push(AnimationFault::Target(held.id));
            }
            let mut terms = held.when.iter().filter_map(|term| term.parameter());
            if terms.any(|(id, number)| !self.is_parameter(id, number)) {
                found.push(AnimationFault::Parameter(held.id));
            }
            let mut sources = 0_usize;
            let mut repeated = false;
            for state in transition_sources(&self.states, held).filter(|_| led) {
                sources = sources.saturating_add(1);
                repeated |= !joined.insert((state.id, held.to));
            }
            let alias = source.is_some_and(|state| state.motion.alias().is_some());
            if alias && led && sources == 0 {
                found.push(AnimationFault::Nowhere(held.id));
            }
            if repeated {
                found.push(AnimationFault::Repeated(held.id));
            }
        }
        for held in &self.states {
            let paced = held.speed_parameter;
            let unpaced = paced.is_some_and(|id| !self.is_parameter(id, true));
            if self.is_unplaced(&held.motion) || unpaced {
                found.push(AnimationFault::Parameter(held.id));
            }
        }
        let paced = self.speed_parameter;
        if paced.is_some_and(|id| !self.is_parameter(id, true)) {
            found.push(AnimationFault::Pace);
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
        let mut named = motion.parameters();
        motion.space().is_some_and(|space| space.axes.is_open())
            || named.any(|id| !self.is_parameter(id, true))
    }
}
