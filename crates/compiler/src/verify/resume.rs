//! Every wait names the part that continues it, and that part takes exactly
//! what the wait hands over.

use super::{bad, local_ty};
use crate::aid::plain;
use crate::ir::{
    Awaited, Function, LocalId, Program, Qual, Signal, SignalId, Term, Ty, Variant, Woken,
};
use crate::refusal::Refusal;
use std::collections::{BTreeMap, BTreeSet};
use visual::graph::{AbilityEvent, AbilityNode};

/// A handler or one of its parts: the function it belongs to, the class it
/// runs as, the handler and the part, 0 being the handler itself.
type Key = (Qual, Qual, u32, u32);

/// The part `function` is, when it can wait or be waited for.
fn key(function: &Function) -> Result<Option<Key>, Refusal> {
    let (handler, part) = match function.variant {
        Variant::Plain | Variant::Any(_) => return Ok(None),
        Variant::Handler { index, .. }
        | Variant::Event { index, .. }
        | Variant::Moment { index, .. } => (index, 0),
        Variant::Resume { handler, part, .. } => {
            if part == 0 || !function.results.is_empty() {
                return Err(bad("a resume that is not a part"));
            }
            (handler, part)
        }
    };
    let owner = function.owner.ok_or(bad("a handler without an owner"))?;
    Ok(Some((function.id, owner, handler, part)))
}

/// The signal an instance of `owner` has.
fn has(program: &Program, owner: Qual, signal: SignalId) -> Result<&Signal, Refusal> {
    let declared = program.signal(signal);
    let declared = declared.filter(|_| program.inherits(owner, signal.owner));
    declared.ok_or(bad("a signal the class lacks"))
}

/// A handler takes its instance and then what its signal carries.
fn signature(program: &Program, function: &Function, signal: SignalId) -> Result<(), Refusal> {
    let owner = function.owner.ok_or(bad("a handler without an owner"))?;
    let class = program.class(owner).ok_or(bad("an unknown class"))?;
    let declared = has(program, owner, signal)?;
    let own = std::iter::once(Ty::Object(owner, class.holding));
    let expected = own.chain(declared.params.iter().map(|(_, ty)| ty.clone()));
    let mut held = Vec::with_capacity(function.params.len());
    for id in &function.params {
        held.push(local_ty(function, *id)?);
    }
    if expected.eq(held) {
        Ok(())
    } else {
        Err(bad("a handler that does not take what its signal carries"))
    }
}

/// The parts of every handler, checked against each other.
pub(super) fn program(program: &Program) -> Result<(), Refusal> {
    let mut parts: BTreeMap<Key, &Function> = BTreeMap::new();
    for function in &program.functions {
        let waits = function
            .blocks
            .iter()
            .any(|block| matches!(block.term, Term::Wait { .. }));
        let Some(key) = key(function)? else {
            if waits {
                return Err(bad("a wait outside a handler"));
            }
            continue;
        };
        if parts.insert(key, function).is_some() {
            return Err(bad("a part defined twice"));
        }
        if let Variant::Handler { signal, .. } = function.variant {
            signature(program, function, signal)?;
        }
        if let Variant::Event { event, .. } = function.variant {
            told(function, event)?;
        }
        if let Variant::Moment { timeline, .. } = function.variant {
            let owner = function.owner.and_then(|owner| program.class(owner));
            let held = owner.into_iter().flat_map(|class| &class.timelines);
            let own = held.into_iter().any(|held| held.id == timeline);
            if !own || function.params.len() != 1 {
                return Err(bad("a moment of a timeline the class lacks"));
            }
        }
    }
    let mut reached = BTreeSet::new();
    for (&(id, owner, handler, _), source) in &parts {
        for block in &source.blocks {
            let Term::Wait {
                awaited,
                part,
                captured,
                carries,
                ..
            } = &block.term
            else {
                continue;
            };
            let key = (id, owner, handler, *part);
            let target = parts.get(&key).filter(|_| *part > 0);
            let target = target.ok_or(bad("a wait without its resume"))?;
            resumes(program, source, target, awaited)?;
            captures(source, target, captured, carries.len())?;
            carried(program, target, carries)?;
            reached.insert(key);
        }
    }
    let orphan = parts.keys().any(|key| key.3 > 0 && !reached.contains(key));
    if orphan {
        return Err(bad("a resume nothing waits for"));
    }
    Ok(())
}

/// The part continues from the very thing that was awaited.
fn resumes(
    program: &Program,
    source: &Function,
    target: &Function,
    awaited: &Awaited,
) -> Result<(), Refusal> {
    let Variant::Resume { by, .. } = target.variant else {
        return Err(bad("a wait that resumes something else"));
    };
    match awaited {
        Awaited::Time(seconds) | Awaited::Restart(seconds) => {
            super::expect(source, *seconds, &Ty::Float)?;
            if by != Woken::Time {
                return Err(bad("a timed wait resumed by a signal"));
            }
        }
        Awaited::Signal {
            signal,
            source: object,
            limit,
        } => {
            program.signal(*signal).ok_or(bad("an undeclared signal"))?;
            super::instance(program, source, *object, signal.owner)?;
            super::expect(source, *limit, &Ty::Float)?;
            if by != Woken::Signal(*signal) {
                return Err(bad("a wait resumed by another signal"));
            }
        }
        Awaited::End { .. } => {
            if by != Woken::End {
                return Err(bad("the end of a job resumed by something else"));
            }
        }
        Awaited::Ability { node, .. } => {
            if by != Woken::Ability(*node) {
                return Err(bad("a wait of an ability resumed by something else"));
            }
        }
    }
    Ok(())
}

/// After what was captured, the resume takes whether the signal arrived,
/// whether the time ran out, and what the signal carries.
fn carried(program: &Program, target: &Function, ids: &[LocalId]) -> Result<(), Refusal> {
    let Variant::Resume { by, .. } = target.variant else {
        return Err(bad("a wait that resumes something else"));
    };
    let params = match by {
        Woken::Time if ids.is_empty() => return Ok(()),
        Woken::Time => return Err(bad("a timed wait that carries something")),
        Woken::Signal(signal) => {
            let signal = program.signal(signal).ok_or(bad("an undeclared signal"))?;
            signal.params.as_slice()
        }
        Woken::End => &[],
        Woken::Ability(node) => return seen(target, node, ids),
    };
    let flags = [Ty::Bool, Ty::Bool].into_iter();
    let expected = flags.chain(params.iter().map(|(_, ty)| ty.clone()));
    let mut held = Vec::with_capacity(ids.len());
    for id in ids {
        held.push(local_ty(target, *id)?);
    }
    if target.params.ends_with(ids) && expected.eq(held) {
        Ok(())
    } else {
        Err(bad("a resume that does not take what its signal carries"))
    }
}

/// After what was captured, the resume takes what the wait of the ability saw,
/// and for one that repeats whether it was the last time.
fn seen(target: &Function, node: AbilityNode, ids: &[LocalId]) -> Result<(), Refusal> {
    let given = node.gives().iter().filter_map(|part| plain(part.1));
    let last = (node == AbilityNode::Repeat).then_some(Ty::Bool);
    let mut held = Vec::with_capacity(ids.len());
    for id in ids {
        held.push(local_ty(target, *id)?);
    }
    if target.params.ends_with(ids) && given.chain(last).eq(held) {
        Ok(())
    } else {
        Err(bad("a resume that does not take what its wait saw"))
    }
}

/// An event of an ability takes its instance and then what the node gives.
fn told(function: &Function, event: AbilityEvent) -> Result<(), Refusal> {
    let node = AbilityNode::On(event);
    let given = node.gives().iter().filter_map(|part| plain(part.1));
    let mut held = Vec::with_capacity(function.params.len());
    for id in function.params.iter().skip(1) {
        held.push(local_ty(function, *id)?);
    }
    if given.eq(held) {
        Ok(())
    } else {
        Err(bad("an event that does not take what its node gives"))
    }
}

fn is_own(function: &Function, receiver: LocalId, owner: Qual) -> Result<bool, Refusal> {
    let ty = local_ty(function, receiver)?;
    Ok(matches!(ty, Ty::Object(class, _) if class == owner))
}

/// The resume takes the instance and then the captured locals, in ascending
/// order, each of the type it had where it was captured.
fn captures(
    source: &Function,
    target: &Function,
    ids: &[LocalId],
    given: usize,
) -> Result<(), Refusal> {
    let owner = source.owner.ok_or(bad("a handler without an owner"))?;
    let receiver = *source
        .params
        .first()
        .ok_or(bad("a handler without an instance"))?;
    let (first, rest) = target
        .params
        .split_first()
        .ok_or(bad("a resume without an instance"))?;
    let (rest, _) = rest.split_at(rest.len().saturating_sub(given));
    if *first != receiver
        || rest != ids
        || ids.contains(&receiver)
        || ids.windows(2).any(|pair| pair.first() >= pair.last())
        || !is_own(source, receiver, owner)?
        || !is_own(target, receiver, owner)?
    {
        return Err(bad("a resume that does not take what was captured"));
    }
    for id in ids {
        let ty = local_ty(source, *id)?;
        if ty != local_ty(target, *id)? || matches!(ty, Ty::Maybe(_)) {
            return Err(bad("an invalid captured local"));
        }
    }
    Ok(())
}
