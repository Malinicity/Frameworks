//! What a transition waits for, as the tree is told it. The end of a clip is its
//! switch mode. One flag alone is the condition of its name, which all share.
//! Anything else is a condition of its own, given its answer at each step.

use super::super::names::Names;
use super::super::ty;
use super::feed::{value_of, variable};
use crate::ir::{Class, Machine};
use visual::semantic::{AnimationCondition, AnimationTransition, PartId};

/// The condition of the tree that is true while what `held` waits for holds. No
/// variable can have this name.
pub(super) fn own(held: PartId) -> String {
    ["when-", &held.0.to_string()].concat()
}

fn terms(held: &AnimationTransition) -> impl Iterator<Item = AnimationCondition> + '_ {
    let terms = held.when.iter().copied();
    terms.filter(|term| *term != AnimationCondition::AtEnd)
}

/// Whether `held` needs a condition of its own.
pub(super) fn computed(held: &AnimationTransition) -> bool {
    let mut terms = terms(held);
    !matches!(
        (terms.next(), terms.next()),
        (None, _) | (Some(AnimationCondition::Parameter(_)), None)
    )
}

/// The name of the condition `held` waits on besides the end of the clip; the
/// outer `None` when it names a parameter that is not there.
pub(super) fn condition(machine: &Machine, held: &AnimationTransition) -> Option<Option<String>> {
    let mut named = terms(held).filter_map(AnimationCondition::parameter);
    if !named.all(|(id, _)| variable(machine, id).is_some()) {
        return None;
    }
    if computed(held) {
        return Some(Some(own(held.id)));
    }
    let flag = terms(held).find_map(AnimationCondition::parameter);
    Some(flag.and_then(|(id, _)| variable(machine, id).map(|fed| fed.name.clone())))
}

/// What the condition of its own of `held` is given, from the instance `held`.
pub(super) fn answer(
    names: &Names<'_>,
    (class, machine): (&Class, &Machine),
    held: &AnimationTransition,
) -> Option<String> {
    if !computed(held) {
        return None;
    }
    let read = |id| Some(value_of(names, class, variable(machine, id)?));
    let each = terms(held).map(|term| match term {
        AnimationCondition::Parameter(id) => read(id),
        AnimationCondition::Not(id) => Some(["!", &read(id)?].concat()),
        AnimationCondition::Compare {
            parameter,
            comparison,
            against,
        } => {
            let number = read(parameter)?;
            let against = ty::float(against.get());
            Some([&number, " ", comparison.operator(), " ", &against].concat())
        }
        AnimationCondition::AtEnd => None,
    });
    let each: Vec<String> = each.collect::<Option<_>>()?;
    Some(["(", &each.join(" && "), ").to_variant()"].concat())
}
