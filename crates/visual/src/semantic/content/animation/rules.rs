//! The rules of a state machine: what a transition waits for, all of it, the states it
//! leaves and which one is taken. The model, the preview of the editor and the
//! compiler all go by these.

use super::{Animation, AnimationState, AnimationTransition, ParameterValue, StateAlias};
use crate::graph::Float;
use crate::semantic::content::PartId;

/// What is added to the priority of a transition that waits for the end.
const AFTER_CONDITIONS: u16 = 256;

/// How a number parameter is compared with the value a transition names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Comparison {
    Less,
    AtMost,
    Equal,
    NotEqual,
    AtLeast,
    Greater,
}

impl Comparison {
    pub const ALL: [Self; 6] = [
        Self::Less,
        Self::AtMost,
        Self::Equal,
        Self::NotEqual,
        Self::AtLeast,
        Self::Greater,
    ];

    /// The operator of Rust that makes it, as the compiler writes it.
    pub const fn operator(self) -> &'static str {
        match self {
            Self::Less => "<",
            Self::AtMost => "<=",
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::AtLeast => ">=",
            Self::Greater => ">",
        }
    }

    /// What `operator` answers of `value` and `against`.
    pub fn holds(self, value: f64, against: f64) -> bool {
        let Some(order) = value.partial_cmp(&against) else {
            return self == Self::NotEqual;
        };
        match self {
            Self::Less => order.is_lt(),
            Self::AtMost => order.is_le(),
            Self::Equal => order.is_eq(),
            Self::NotEqual => order.is_ne(),
            Self::AtLeast => order.is_ge(),
            Self::Greater => order.is_gt(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnimationCondition {
    /// The clip of the state reached its end.
    AtEnd,
    /// The flag parameter is true.
    Parameter(PartId),
    /// The flag parameter is false.
    Not(PartId),
    /// The number parameter compares so with a value.
    Compare {
        parameter: PartId,
        comparison: Comparison,
        against: Float,
    },
}

impl AnimationCondition {
    /// The parameter it reads, and whether that one has to be a number.
    pub const fn parameter(self) -> Option<(PartId, bool)> {
        match self {
            Self::AtEnd => None,
            Self::Parameter(id) | Self::Not(id) => Some((id, false)),
            Self::Compare { parameter, .. } => Some((parameter, true)),
        }
    }

    /// Whether it holds, given the values of the parameters and whether the
    /// clip has ended. A parameter without a value of its kind holds nothing.
    pub fn holds(self, value: impl Fn(PartId) -> Option<ParameterValue>, ended: bool) -> bool {
        match self {
            Self::AtEnd => ended,
            Self::Parameter(id) => matches!(value(id), Some(ParameterValue::Flag(true))),
            Self::Not(id) => matches!(value(id), Some(ParameterValue::Flag(false))),
            Self::Compare {
                parameter,
                comparison,
                against,
            } => matches!(
                value(parameter),
                Some(ParameterValue::Number(held)) if comparison.holds(held.get(), against.get())
            ),
        }
    }
}

impl StateAlias {
    pub fn covers(&self, state: PartId) -> bool {
        match self {
            Self::Every => true,
            Self::Of(states) => states.contains(&state),
        }
    }
}

impl AnimationTransition {
    /// Whether the end of the clip is one of the things it waits for.
    pub fn waits_for_end(&self) -> bool {
        self.when.contains(&AnimationCondition::AtEnd)
    }

    /// Whether all it waits for holds, as `AnimationCondition::holds` tells of
    /// each.
    pub fn holds(&self, value: impl Fn(PartId) -> Option<ParameterValue>, ended: bool) -> bool {
        self.when.iter().all(|term| term.holds(&value, ended))
    }

    /// Of those that could be taken, the one with the lowest is. One that waits
    /// for parameters only goes before one that also waits for the end of the
    /// clip, then the lower priority number, then the one made first. The number
    /// is the priority the compiler gives the engine.
    pub fn precedence(&self) -> (u16, PartId) {
        let after = if self.waits_for_end() {
            AFTER_CONDITIONS
        } else {
            0
        };
        (after.saturating_add(u16::from(self.priority)), self.id)
    }
}

/// The states among `states` that `held` leads from: its source, or every one
/// its alias stands for. Never the state it leads to, nor an alias.
pub fn transition_sources<'a>(
    states: &'a [AnimationState],
    held: &AnimationTransition,
) -> impl Iterator<Item = &'a AnimationState> + use<'a> {
    let (from, to) = (held.from, held.to);
    let source = states.iter().find(|state| state.id == from);
    let alias = source.and_then(|state| state.motion.alias());
    states.iter().filter(move |state| {
        state.motion.alias().is_none()
            && state.id != to
            && match alias {
                Some(alias) => alias.covers(state.id),
                None => state.id == from,
            }
    })
}

impl Animation {
    /// The transition a machine in `from` takes, given the values of its
    /// parameters (those without one have the value they start with) and whether
    /// its clip has ended: of those that leave the state, lead to one and whose
    /// condition holds, the first by precedence.
    pub fn winner(
        &self,
        from: PartId,
        given: impl Fn(PartId) -> Option<ParameterValue>,
        ended: bool,
    ) -> Option<&AnimationTransition> {
        let value = |id| {
            let held = self.parameter(id);
            held.and_then(|held| given(id).or(Some(held.start)))
        };
        self.transitions
            .iter()
            .filter(|held| self.state(held.to).is_some())
            .filter(|held| transition_sources(&self.states, held).any(|state| state.id == from))
            .filter(|held| held.holds(value, ended))
            .min_by_key(|held| held.precedence())
    }
}
