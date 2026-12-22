//! A use of a member of the engine: what it is given and what it gives.

use super::{assigned, atom_ty, bad, expect, instance};
use crate::ir::{Atom, Function, LocalId, Program, Ty};
use crate::native::{Act, Native, NativeClass};
use crate::refusal::Refusal;
use visual::graph::Builtin;
use visual::semantic::{NativeSort, Receiver, is_scripting};

/// Whether `ty` is the type of the values the engine calls `owner`.
fn is_value(ty: &Ty, owner: &NativeClass) -> bool {
    match ty {
        Ty::Text => *owner.name == *visual::catalog::TEXT,
        Ty::Builtin(of) => Builtin::of_label(&owner.name) == Some(*of),
        _ => false,
    }
}

pub(super) fn check(
    program: &Program,
    function: &Function,
    (dst, what): (Option<LocalId>, &Native),
    receiver: Option<Atom>,
    args: &[Option<Atom>],
) -> Result<(), Refusal> {
    let owner = program.native(what.owner);
    let owner = owner.ok_or(bad("a member of an unknown native class"))?;
    let free = matches!(
        what.act,
        Act::Call {
            receiver: Receiver::Static,
            ..
        } | Act::Invoke {
            receiver: Receiver::Static,
        }
    );
    if is_scripting(&owner.sort, &owner.name, &owner.lineage) {
        return Err(bad("a member of a script"));
    }
    match (&owner.sort, receiver) {
        (NativeSort::Singleton | NativeSort::Utility, None) => {}
        (_, None) if free => {}
        (NativeSort::Class | NativeSort::Script { .. }, Some(atom)) if !free => {
            instance(program, function, atom, what.owner)?;
        }
        (NativeSort::Builtin, Some(atom)) if !free => {
            if !is_value(&atom_ty(function, atom)?, owner) {
                return Err(bad("a method of another value type"));
            }
        }
        _ => return Err(bad("a native member without what it works on")),
    }
    if args.len() != what.args.len() {
        return Err(bad("a native call with the wrong number of values"));
    }
    for (slot, atom) in what.args.iter().zip(args) {
        match atom {
            Some(atom) => expect(function, *atom, &slot.ty)?,
            None if slot.optional => {}
            None => return Err(bad("a native call without a value it needs")),
        }
    }
    match (dst, &what.result) {
        (Some(dst), Some(slot)) => assigned(function, dst, &slot.ty),
        (None, _) => Ok(()),
        (Some(_), None) => Err(bad("a result of a native member that gives none")),
    }
}
