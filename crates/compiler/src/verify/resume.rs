//! Every wait names the part that continues it, and that part takes exactly
//! what the wait hands over.

use super::{bad, local_ty};
use crate::ir::{Awaited, Function, LocalId, Program, Qual, Term, Ty, Variant};
use crate::refusal::Refusal;
use std::collections::{BTreeMap, BTreeSet};
use visual::graph::SymbolId;

/// A handler or one of its parts: the function it belongs to, the class it
/// runs as, the handler and the part, 0 being the handler itself.
type Key = (Qual, Qual, u32, u32);

/// The part `function` is, when it can wait or be waited for.
fn key(function: &Function) -> Result<Option<Key>, Refusal> {
    let (handler, part) = match function.variant {
        Variant::Plain => return Ok(None),
        Variant::Handler { index, .. } => (index, 0),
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

/// A handler takes its instance and then what its signal carries.
fn signature(program: &Program, function: &Function, signal: SymbolId) -> Result<(), Refusal> {
    let owner = function.owner.ok_or(bad("a handler without an owner"))?;
    let class = program.class(owner).ok_or(bad("an unknown class"))?;
    let declared = class.signals.iter().find(|item| item.id == signal);
    let declared = declared.ok_or(bad("a handler of a signal the class lacks"))?;
    let expected =
        std::iter::once(Ty::Object(owner)).chain(declared.params.iter().map(|(_, ty)| ty.clone()));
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
    }
    let mut reached = BTreeSet::new();
    for (&(id, owner, handler, _), source) in &parts {
        for block in &source.blocks {
            let Term::Wait {
                awaited,
                part,
                captured,
                ..
            } = &block.term
            else {
                continue;
            };
            let key = (id, owner, handler, *part);
            let target = parts.get(&key).filter(|_| *part > 0);
            let target = target.ok_or(bad("a wait without its resume"))?;
            resumes(program, source, target, awaited)?;
            captures(source, target, captured)?;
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
    let Variant::Resume { signal: woken, .. } = target.variant else {
        return Err(bad("a wait that resumes something else"));
    };
    match awaited {
        Awaited::Time(seconds) => {
            super::expect(source, *seconds, &Ty::Float)?;
            if woken.is_some() {
                return Err(bad("a timed wait resumed by a signal"));
            }
        }
        Awaited::Signal(signal) => {
            let owner = source.owner.ok_or(bad("a handler without an owner"))?;
            let class = program.class(owner).ok_or(bad("an unknown class"))?;
            if !class.signals.iter().any(|item| item.id == *signal) {
                return Err(bad("a wait for a signal the class lacks"));
            }
            if woken != Some(*signal) {
                return Err(bad("a wait resumed by another signal"));
            }
        }
    }
    Ok(())
}

/// The resume takes the instance and then the captured locals, in ascending
/// order, each of the type it had where it was captured.
fn captures(source: &Function, target: &Function, ids: &[LocalId]) -> Result<(), Refusal> {
    let owner = source.owner.ok_or(bad("a handler without an owner"))?;
    let receiver = *source
        .params
        .first()
        .ok_or(bad("a handler without an instance"))?;
    let (first, rest) = target
        .params
        .split_first()
        .ok_or(bad("a resume without an instance"))?;
    if *first != receiver
        || rest != ids
        || ids.contains(&receiver)
        || ids.windows(2).any(|pair| pair.first() >= pair.last())
        || local_ty(source, receiver)? != Ty::Object(owner)
        || local_ty(target, receiver)? != Ty::Object(owner)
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
