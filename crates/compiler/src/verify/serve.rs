//! Uses of the support code, against what each of them says it takes.

use super::{assigned, atom_ty, bad, expect};
use crate::aid::Aid;
use crate::ir::{Atom, Function, LocalId, Program, Qual, Ty};
use crate::refusal::Refusal;

type Passed<'a> = (&'a [Option<LocalId>], &'a [Atom]);

pub(super) fn check(
    program: &Program,
    function: &Function,
    (what, class): (Aid, Option<Qual>),
    (dsts, args): Passed<'_>,
) -> Result<(), Refusal> {
    let (takes, gives) = (what.takes(), what.gives());
    let rest = args.get(takes.len()..);
    let rest = rest.ok_or(bad("a job of the engine given less than it takes"))?;
    let carried = |atom: &Atom| atom_ty(function, *atom).is_ok_and(|ty| crate::emit::crosses(&ty));
    let open = matches!(what, Aid::Send(_)) && rest.iter().all(carried);
    if !(rest.is_empty() || open) || gives.len() != dsts.len() {
        return Err(bad("a job of the engine given something else"));
    }
    let known = |id: Qual| {
        if what.writes() {
            return program.structures.iter().any(|held| held.id == id);
        }
        match what {
            Aid::Row | Aid::Rows => return program.tables.iter().any(|held| held.id == id),
            _ if what.holds() => return plays(program, function, id),
            _ => {}
        }
        program.class(id).is_some() || program.native(id).is_some()
    };
    if class.is_some_and(|id| !known(id)) {
        return Err(bad("a job of the engine on an unknown class"));
    }
    given(function, what, args)?;
    let class = match what {
        Aid::Row => {
            let table = program.tables.iter().find(|held| Some(held.id) == class);
            table.map(|held| held.of)
        }
        _ => class,
    };
    for (ty, dst) in gives.iter().zip(dsts) {
        let Some(dst) = *dst else {
            continue;
        };
        match ty {
            Some(ty) => assigned(function, dst, ty)?,
            None => {
                let held = super::local_ty(function, dst)?;
                let of = match &held {
                    Ty::List(of) => of,
                    other => other,
                };
                let same =
                    matches!(of, Ty::Object(found, _) | Ty::Struct(found) if Some(*found) == class);
                if !what.refers(&held) || !same {
                    return Err(bad("a job of the engine that gives something else"));
                }
            }
        }
    }
    Ok(())
}

/// Whether the instance `function` runs as has the timeline.
fn plays(program: &Program, function: &Function, id: Qual) -> bool {
    let class = function.owner.and_then(|owner| program.class(owner));
    class.is_some_and(|class| class.timelines.iter().any(|held| held.id == id))
}

/// What the job is given, one by one.
fn given(function: &Function, what: Aid, args: &[Atom]) -> Result<(), Refusal> {
    for (ty, atom) in what.takes().iter().zip(args) {
        match ty {
            Some(ty) => expect(function, *atom, ty)?,
            None if what.refers(&atom_ty(function, *atom)?) => {}
            None => return Err(bad("a job of the engine without its object")),
        }
    }
    Ok(())
}

/// A job whose end is waited for.
pub(super) fn started(function: &Function, what: Aid, args: &[Atom]) -> Result<(), Refusal> {
    if !what.starts() || what.takes().len() != args.len() {
        return Err(bad("a wait for the end of something else"));
    }
    given(function, what, args)
}
