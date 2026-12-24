//! What an alias stands for and what a transition compares, as edits of the
//! machine.

use super::{Chosen, Msg, drafts};
use crate::studio::contents::number;
use visual::semantic::{
    Animation, AnimationCondition, AnimationEdit, PartId, StateAlias, TransitionDraft,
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

/// The edit that a button of an alias or of a condition makes.
pub(super) fn changed(
    message: &Msg,
    machine: &Animation,
    chosen: Chosen<'_>,
) -> Option<(&'static str, AnimationEdit)> {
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
        (Msg::Comparison(comparison), Chosen::Transition(held)) => {
            let AnimationCondition::Compare {
                parameter, against, ..
            } = held.condition
            else {
                return None;
            };
            let condition = AnimationCondition::Compare {
                parameter,
                comparison: *comparison,
                against,
            };
            let draft = TransitionDraft {
                condition,
                ..drafts::draft(held)
            };
            let edit = AnimationEdit::SetTransition {
                transition: held.id,
                draft,
            };
            Some(("Transition changed", edit))
        }
        _ => None,
    }
}

/// The edit that writes the value the chosen transition compares with.
pub(super) fn compared(
    text: &str,
    chosen: Chosen<'_>,
) -> Result<Option<AnimationEdit>, &'static str> {
    let Chosen::Transition(held) = chosen else {
        return Ok(None);
    };
    let AnimationCondition::Compare {
        parameter,
        comparison,
        ..
    } = held.condition
    else {
        return Ok(None);
    };
    let condition = AnimationCondition::Compare {
        parameter,
        comparison,
        against: number(text)?,
    };
    Ok(Some(AnimationEdit::SetTransition {
        transition: held.id,
        draft: TransitionDraft {
            condition,
            ..drafts::draft(held)
        },
    }))
}
