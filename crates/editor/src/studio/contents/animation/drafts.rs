//! What a new part starts as, and the edit that a typed field makes.

use super::{Chosen, Typed, motion, rules};
use crate::studio::contents::number;
use visual::graph::Float;
use visual::semantic::{
    Animation, AnimationCondition, AnimationEdit, AnimationTransition, ParameterValue,
    TransitionDraft,
};

/// The crossfade a new transition has, in seconds.
const FADE: f64 = 0.2;
const NOT_A_PRIORITY: &str = "Write a whole number from 0 to 255";

pub(super) fn draft(held: &AnimationTransition) -> TransitionDraft {
    TransitionDraft {
        from: held.from,
        to: held.to,
        fade: held.fade,
        priority: held.priority,
        when: held.when.clone(),
    }
}

/// `base`, or `base` with the first number that no name of `taken` has.
pub(super) fn free<'a>(base: &str, taken: impl Iterator<Item = &'a str> + Clone) -> Box<str> {
    let mut name = String::from(base);
    let mut number = 1_usize;
    while taken.clone().any(|held| held == name) {
        number = number.saturating_add(1);
        name = [base, &number.to_string()].concat();
    }
    name.into()
}

/// The transition a new one starts as: from the chosen state, to the first it
/// does not lead to yet, at the end of the clip.
pub(super) fn joining(machine: &Animation, chosen: Chosen<'_>) -> Option<TransitionDraft> {
    let from = match chosen {
        Chosen::State(held) => held.id,
        Chosen::Transition(held) if machine.state(held.from).is_some() => held.from,
        _ => machine.entry,
    };
    // No transition leads to an alias, and one from an alias to a state it
    // stands for does not leave that one.
    let others = || {
        let states = machine.states.iter();
        states.filter(|state| state.id != from && state.motion.alias().is_none())
    };
    let joined = |to| {
        let mut held = machine.transitions.iter();
        held.any(|held| held.from == from && held.to == to)
    };
    let stood = |to| {
        let alias = machine.state(from).and_then(|held| held.motion.alias());
        alias.is_some_and(|alias| alias.covers(to))
    };
    let to = others().find(|state| !joined(state.id) && !stood(state.id));
    let to = to.or_else(|| others().find(|state| !joined(state.id)));
    let to = to.or_else(|| others().next())?.id;
    Some(TransitionDraft {
        from,
        to,
        fade: Float::new(FADE)?,
        priority: 0,
        when: vec![AnimationCondition::AtEnd],
    })
}

/// The edit that writes `text` in the field `part`, if it is one of `chosen`.
pub(super) fn written(
    part: Typed,
    text: &str,
    machine: &Animation,
    chosen: Chosen<'_>,
) -> Result<Option<AnimationEdit>, &'static str> {
    Ok(Some(match (part, chosen) {
        (Typed::Player, Chosen::Machine) => AnimationEdit::Bind {
            class: machine.class,
            player: text.trim().into(),
        },
        (Typed::StateName, Chosen::State(held)) => AnimationEdit::RenameState {
            state: held.id,
            name: text.trim().into(),
        },
        (Typed::Fade, Chosen::Transition(held)) => AnimationEdit::SetTransition {
            transition: held.id,
            draft: TransitionDraft {
                fade: number(text)?,
                ..draft(held)
            },
        },
        (Typed::Priority, Chosen::Transition(held)) => AnimationEdit::SetTransition {
            transition: held.id,
            draft: TransitionDraft {
                priority: text.trim().parse().map_err(|_| NOT_A_PRIORITY)?,
                ..draft(held)
            },
        },
        (Typed::ParameterName, Chosen::Parameter(held)) => AnimationEdit::SetParameter {
            parameter: held.id,
            name: text.trim().into(),
            start: held.start,
        },
        (Typed::ParameterStart, Chosen::Parameter(held)) => AnimationEdit::SetParameter {
            parameter: held.id,
            name: held.name.clone(),
            start: ParameterValue::Number(number(text)?),
        },
        (Typed::Speed, Chosen::State(held)) => AnimationEdit::SetSpeed {
            state: held.id,
            speed: number(text)?,
            parameter: held.speed_parameter,
        },
        (Typed::Against(at), _) => return rules::compared(at, text, chosen),
        _ => return motion::written(part, text, machine, chosen),
    }))
}
