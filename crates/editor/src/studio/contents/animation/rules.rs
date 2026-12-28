//! What an alias stands for, what a transition waits for and how fast things
//! play, as edits of the machine.

use super::{Chosen, Msg, drafts};
use crate::studio::contents::number;
use visual::graph::Float;
use visual::semantic::{
    Animation, AnimationCondition, AnimationEdit, AnimationTransition, Comparison, ParameterValue,
    PartId, StateAlias, TransitionDraft,
};

/// The states an alias can stand for.
fn plain(machine: &Animation) -> impl Iterator<Item = PartId> {
    let states = machine.states.iter();
    states
        .filter(|held| held.motion.alias().is_none())
        .map(|held| held.id)
}

/// `alias` with `state` stood for, or no more.
fn flipped(machine: &Animation, alias: &StateAlias, state: PartId) -> StateAlias {
    let mut states = match alias {
        StateAlias::Every => plain(machine).collect(),
        StateAlias::Of(states) => states.clone(),
    };
    if states.contains(&state) {
        states.retain(|held| *held != state);
    } else {
        states.push(state);
    }
    StateAlias::Of(states)
}

/// Everything a transition could wait for: each flag true or false, each number
/// compared by `comparison` with `against`, and the end of the clip.
pub fn offered(
    machine: &Animation,
    (comparison, against): (Comparison, Float),
) -> impl Iterator<Item = AnimationCondition> + '_ {
    let each = machine.parameters.iter().flat_map(move |held| {
        let parameter = held.id;
        match held.start {
            ParameterValue::Flag(_) => [
                Some(AnimationCondition::Parameter(parameter)),
                Some(AnimationCondition::Not(parameter)),
            ],
            ParameterValue::Number(_) => {
                let compared = AnimationCondition::Compare {
                    parameter,
                    comparison,
                    against,
                };
                [Some(compared), None]
            }
        }
    });
    each.flatten().chain([AnimationCondition::AtEnd])
}

/// What `held` waits for besides, when one more is asked: the first it does not
/// wait for, of a flag it does not name yet.
fn another(machine: &Animation, held: &AnimationTransition) -> Option<AnimationCondition> {
    let mut offered = offered(machine, (Comparison::Greater, Float::ZERO));
    offered.find(|condition| {
        let flag = condition.parameter().filter(|(_, number)| !number);
        let named = |term: &AnimationCondition| {
            term == condition || (flag.is_some() && term.parameter() == flag)
        };
        !held.when.iter().any(named)
    })
}

fn waiting(held: &AnimationTransition, when: Vec<AnimationCondition>) -> AnimationEdit {
    let draft = TransitionDraft {
        when,
        ..drafts::draft(held)
    };
    AnimationEdit::SetTransition {
        transition: held.id,
        draft,
    }
}

/// `held` with the thing at `at` it waits for as `change` leaves it.
fn term(
    held: &AnimationTransition,
    at: u8,
    change: impl FnOnce(&mut AnimationCondition),
) -> Option<AnimationEdit> {
    let mut when = held.when.clone();
    change(when.get_mut(usize::from(at))?);
    Some(waiting(held, when))
}

/// The edit that a button of an alias, of a condition or of a speed makes.
pub(super) fn changed(
    message: &Msg,
    machine: &Animation,
    chosen: Chosen<'_>,
) -> Option<(&'static str, AnimationEdit)> {
    let transition = |edit: Option<AnimationEdit>| Some(("Transition changed", edit?));
    match (message, chosen) {
        (Msg::Stands(named), Chosen::State(held)) => {
            let now = held.motion.alias()?;
            let alias = match *named {
                Some(state) => flipped(machine, now, state),
                None if *now == StateAlias::Every => StateAlias::Of(plain(machine).collect()),
                None => StateAlias::Every,
            };
            let state = held.id;
            let edit = AnimationEdit::SetAlias { state, alias };
            Some(("Alias changed", edit))
        }
        (Msg::Condition(at, condition), Chosen::Transition(held)) => {
            transition(term(held, *at, |now| *now = *condition))
        }
        (Msg::AddCondition, Chosen::Transition(held)) => {
            let mut when = held.when.clone();
            when.push(another(machine, held)?);
            transition(Some(waiting(held, when)))
        }
        (Msg::RemoveCondition(at), Chosen::Transition(held)) => {
            let mut when = held.when.clone();
            let at = usize::from(*at);
            if at >= when.len() {
                return None;
            }
            when.remove(at);
            transition(Some(waiting(held, when)))
        }
        (Msg::Comparison(at, comparison), Chosen::Transition(held)) => {
            transition(term(held, *at, |now| {
                if let AnimationCondition::Compare {
                    comparison: kept, ..
                } = now
                {
                    *kept = *comparison;
                }
            }))
        }
        (Msg::SpeedBy(parameter), Chosen::State(held)) => {
            let edit = AnimationEdit::SetSpeed {
                state: held.id,
                speed: held.speed,
                parameter: *parameter,
            };
            Some(("State changed", edit))
        }
        (Msg::Pace(parameter), Chosen::Machine) => {
            let edit = AnimationEdit::SetSpeedParameter(*parameter);
            Some(("Speed parameter changed", edit))
        }
        _ => None,
    }
}

/// The edit that writes the value the thing at `at` of the chosen transition
/// compares with.
pub(super) fn compared(
    at: u8,
    text: &str,
    chosen: Chosen<'_>,
) -> Result<Option<AnimationEdit>, &'static str> {
    let Chosen::Transition(held) = chosen else {
        return Ok(None);
    };
    let value = number(text)?;
    Ok(term(held, at, |now| {
        if let AnimationCondition::Compare { against, .. } = now {
            *against = value;
        }
    }))
}
