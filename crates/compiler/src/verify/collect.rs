//! The signature of every collection operation: what it takes and what it
//! hands back, for the collection type it is applied to.

use super::{assigned, atom_ty, bad, expect};
use crate::ir::{Atom, Function, LocalId, Ty};
use crate::refusal::Refusal;
use visual::graph::Operation;

/// The operands after the collection, and the values the operation yields in
/// output order, for `op` on `collection`.
fn signature(op: Operation, collection: &Ty) -> Result<(Vec<Ty>, Vec<Ty>), Refusal> {
    let whole = collection.clone();
    let wrong = || bad("a collection operation on a type that does not have it");
    let (key, item) = match collection {
        Ty::List(of) => (Ty::Int, (**of).clone()),
        Ty::Set(of) => ((**of).clone(), (**of).clone()),
        Ty::Map(by, of) => ((**by).clone(), (**of).clone()),
        _ => {
            return Err(bad(
                "a collection operation on something that is no collection",
            ));
        }
    };
    let is_list = matches!(collection, Ty::List(_));
    let is_set = matches!(collection, Ty::Set(_));
    Ok(match op {
        Operation::Length => (vec![], vec![Ty::Int]),
        Operation::Contains => (
            vec![if is_list { item.clone() } else { key }],
            vec![Ty::Bool],
        ),
        Operation::Get if !is_set => (vec![key], vec![item, Ty::Bool]),
        Operation::Append if is_list => (vec![item], vec![whole]),
        Operation::Replace if is_list => (vec![key, item], vec![whole, Ty::Bool]),
        Operation::Insert if !is_list => {
            let mut operands = vec![key];
            if !is_set {
                operands.push(item);
            }
            (operands, vec![whole])
        }
        Operation::Remove => (vec![key], vec![whole, Ty::Bool]),
        Operation::Union | Operation::Intersection | Operation::Difference if is_set => {
            (vec![whole.clone()], vec![whole])
        }
        _ => return Err(wrong()),
    })
}

pub(super) fn check(
    function: &Function,
    op: Operation,
    collection: &Ty,
    dsts: &[Option<LocalId>; 2],
    args: &[Atom],
) -> Result<(), Refusal> {
    let (operands, yields) = signature(op, collection)?;
    let Some((first, rest)) = args.split_first() else {
        return Err(bad("a collection operation without its collection"));
    };
    if atom_ty(function, *first)? != *collection {
        return Err(bad("a collection operation on a value of another type"));
    }
    if rest.len() != operands.len() {
        return Err(bad(
            "a collection operation with the wrong number of operands",
        ));
    }
    for (atom, ty) in rest.iter().zip(&operands) {
        expect(function, *atom, ty)?;
    }
    for (slot, dst) in dsts.iter().enumerate() {
        match (dst, yields.get(slot)) {
            (Some(local), Some(ty)) => assigned(function, *local, ty)?,
            (Some(_), None) => return Err(bad("a collection result that the operation lacks")),
            (None, _) => {}
        }
    }
    Ok(())
}
