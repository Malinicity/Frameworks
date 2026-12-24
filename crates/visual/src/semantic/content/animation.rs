//! An animation state machine: states that each play a clip, the one it
//! starts in, and the transitions between them with what each waits for.
//! Nothing here is run; `winner` states which transition a machine takes.

mod edit;

pub use edit::{AnimationEdit, TransitionDraft};

use super::PartId;
use super::widget::{is_node_name, is_short};
use crate::graph::{Float, SymbolId};
use crate::semantic::valid_identifier;
use std::collections::BTreeSet;

pub const MAX_ANIMATION_STATES: usize = 64;
pub const MAX_ANIMATION_TRANSITIONS: usize = 256;
pub const MAX_ANIMATION_PARAMETERS: usize = 32;
/// The longest crossfade, in seconds.
pub const MAX_CROSSFADE: f64 = 60.0;
/// The longest path to the player, in characters.
pub const MAX_PLAYER_PATH: usize = 256;

/// States, transitions and parameters are each kept in the order they were
/// made, which is that of their identities.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Animation {
    pub states: Vec<AnimationState>,
    pub transitions: Vec<AnimationTransition>,
    pub parameters: Vec<AnimationParameter>,
    /// The state it starts in.
    pub entry: PartId,
    /// The class whose instances build it, and whose boolean variables of the
    /// same names are its parameters; none while none is chosen.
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
    /// The clip it plays; empty while none is chosen.
    pub clip: Box<str>,
}

/// A flag the game sets, which a transition can wait for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnimationParameter {
    pub id: PartId,
    pub name: Box<str>,
    pub start: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnimationCondition {
    /// The clip of the state reached its end.
    AtEnd,
    /// The parameter is true.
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
    /// The state has no clip.
    Clip(PartId),
    /// The transition leads from a state that is gone.
    Source(PartId),
    /// The transition leads to a state that is gone.
    Target(PartId),
    /// The transition waits for a parameter that is gone.
    Parameter(PartId),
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
    Identity,
}

impl AnimationError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::Size => {
                "A state machine holds 1 to 64 states, at most 256 transitions and 32 parameters."
            }
            Self::Name => {
                "A state or clip name has at most 64 characters, without control characters; a state name is not empty and has no . : @ / \" %, and a parameter is named as an identifier."
            }
            Self::RepeatedName => "Another state or parameter of the machine has that name.",
            Self::Entry => {
                "A machine starts in one of its states. Choose another before deleting this one."
            }
            Self::Missing => "That state, transition or parameter is not in the machine.",
            Self::Transition => {
                "A transition joins two different states and crossfades for 0 to 60 seconds."
            }
            Self::Player => {
                "The path to the AnimationPlayer has at most 256 characters, without control characters."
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
            clip: "".into(),
        };
        Self {
            entry: idle.id,
            class: None,
            player: "".into(),
            states: vec![idle],
            transitions: Vec::new(),
            parameters: Vec::new(),
            issued: 1,
        }
    }
}

fn ascending(ids: impl Iterator<Item = PartId>) -> bool {
    let mut last = PartId(0);
    let mut ids = ids;
    ids.all(|id| std::mem::replace(&mut last, id) < id)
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

    /// The transition a machine in `from` takes, given the parameters that are
    /// true and whether its clip has ended: of those whose condition holds and
    /// that lead to a state, the one with the lowest priority number, and of
    /// those with the same, the one made first.
    pub fn winner(
        &self,
        from: PartId,
        holds: impl Fn(PartId) -> bool,
        ended: bool,
    ) -> Option<&AnimationTransition> {
        let ready = |condition| match condition {
            AnimationCondition::AtEnd => ended,
            AnimationCondition::Parameter(id) => self.parameter(id).is_some() && holds(id),
        };
        self.transitions
            .iter()
            .filter(|held| held.from == from && self.state(held.to).is_some())
            .filter(|held| ready(held.condition))
            .min_by_key(|held| (held.priority, held.id))
    }

    /// Its states without a clip, then what its transitions name that is gone.
    pub fn faults(&self) -> Vec<AnimationFault> {
        let clipless = self.states.iter().filter(|held| held.clip.is_empty());
        let mut found: Vec<_> = clipless.map(|held| AnimationFault::Clip(held.id)).collect();
        for held in &self.transitions {
            if self.state(held.from).is_none() {
                found.push(AnimationFault::Source(held.id));
            }
            if self.state(held.to).is_none() {
                found.push(AnimationFault::Target(held.id));
            }
            if let AnimationCondition::Parameter(id) = held.condition
                && self.parameter(id).is_none()
            {
                found.push(AnimationFault::Parameter(held.id));
            }
        }
        found
    }

    pub fn admit(&self) -> Result<(), AnimationError> {
        if self.states.is_empty()
            || self.states.len() > MAX_ANIMATION_STATES
            || self.transitions.len() > MAX_ANIMATION_TRANSITIONS
            || self.parameters.len() > MAX_ANIMATION_PARAMETERS
        {
            return Err(AnimationError::Size);
        }
        if self.player.chars().count() > MAX_PLAYER_PATH
            || self.player.chars().any(char::is_control)
        {
            return Err(AnimationError::Player);
        }
        self.admit_identities()?;
        let mut names = BTreeSet::new();
        for state in &self.states {
            if !is_node_name(&state.name) || !is_short(&state.clip) {
                return Err(AnimationError::Name);
            }
            if !names.insert(&*state.name) {
                return Err(AnimationError::RepeatedName);
            }
        }
        let mut names = BTreeSet::new();
        for parameter in &self.parameters {
            if !valid_identifier(&parameter.name) {
                return Err(AnimationError::Name);
            }
            if !names.insert(&*parameter.name) {
                return Err(AnimationError::RepeatedName);
            }
        }
        let joins = |held: &AnimationTransition| {
            held.from != held.to && (0.0..=MAX_CROSSFADE).contains(&held.fade.get())
        };
        if !self.transitions.iter().all(joins) {
            return Err(AnimationError::Transition);
        }
        match self.state(self.entry) {
            Some(_) => Ok(()),
            None => Err(AnimationError::Entry),
        }
    }

    /// Every part has an identity of its own that was issued, and so has what a
    /// transition names, so that none of them is ever given to something new.
    fn admit_identities(&self) -> Result<(), AnimationError> {
        let states = || self.states.iter().map(|held| held.id);
        let transitions = || self.transitions.iter().map(|held| held.id);
        let parameters = || self.parameters.iter().map(|held| held.id);
        let ordered = ascending(states()) && ascending(transitions()) && ascending(parameters());
        let given = |id: PartId| id.0 != 0 && id.0 <= self.issued;
        let mut seen = BTreeSet::new();
        let mut own = states().chain(transitions()).chain(parameters());
        let own = own.all(|id| given(id) && seen.insert(id));
        let mut named = self.transitions.iter().flat_map(|held| {
            let waits = match held.condition {
                AnimationCondition::Parameter(id) => Some(id),
                AnimationCondition::AtEnd => None,
            };
            [Some(held.from), Some(held.to), waits]
        });
        let named = named.all(|id| id.is_none_or(given));
        (ordered && own && named)
            .then_some(())
            .ok_or(AnimationError::Identity)
    }
}
