//! The signature of every collection operation: what it takes and what it
//! hands back, for the collection type it is applied to.

use super::{assigned, atom_ty, bad, expect};
use crate::ir::{Atom, Function, LocalId, Ty};
use crate::refusal::Refusal;
use visual::graph::{Builtin, Operation};

/// Whether the engine writes values of `ty` as text.
fn is_shown(ty: &Ty) -> bool {
    match ty {
        Ty::Int | Ty::Float | Ty::Bool => true,
        Ty::Builtin(of) => !matches!(of, Builtin::Rid | Builtin::Callable),
        _ => false,
    }
}

/// The same as `signature`, of a text.
fn textual(op: Operation) -> Option<(Vec<Ty>, Vec<Ty>)> {
    let text = || Ty::Text;
    Some(match op {
        Operation::Length => (vec![], vec![Ty::Int]),
        Operation::Contains | Operation::StartsWith | Operation::EndsWith => {
            (vec![text()], vec![Ty::Bool])
        }
        Operation::Find => (vec![text()], vec![Ty::Int, Ty::Bool]),
        Operation::Reverse | Operation::Upper | Operation::Lower | Operation::Trim => {
            (vec![], vec![text()])
        }
        Operation::Slice => (vec![Ty::Int, Ty::Int], vec![text()]),
        Operation::Concatenate => (vec![text()], vec![text()]),
        Operation::Split => (vec![text()], vec![Ty::List(Box::new(text()))]),
        Operation::Substitute => (vec![text(), text()], vec![text()]),
        Operation::PadStart | Operation::PadEnd => (vec![Ty::Int, text()], vec![text()]),
        Operation::Fill => (vec![Ty::List(Box::new(text()))], vec![text()]),
        Operation::ToInteger => (vec![], vec![Ty::Int, Ty::Bool]),
        Operation::ToFloat => (vec![], vec![Ty::Float, Ty::Bool]),
        Operation::ToName => (vec![], vec![Ty::Builtin(Builtin::StringName)]),
        Operation::ToPath => (vec![], vec![Ty::Builtin(Builtin::NodePath)]),
        _ => return None,
    })
}

/// The operands after the collection, and the values the operation yields in
/// output order, for `op` on `collection`.
fn signature(op: Operation, collection: &Ty) -> Result<(Vec<Ty>, Vec<Ty>), Refusal> {
    if op == Operation::Show && is_shown(collection) {
        return Ok((vec![], vec![Ty::Text]));
    }
    if *collection == Ty::Text {
        return textual(op).ok_or(bad("an operation that a text does not have"));
    }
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
    let of_text = matches!(&item, Ty::Text);
    let ordered = matches!(&item, Ty::Int | Ty::Float | Ty::Text);
    let is_list = matches!(collection, Ty::List(_));
    let is_set = matches!(collection, Ty::Set(_));
    Ok(match op {
        Operation::Length => (vec![], vec![Ty::Int]),
        Operation::Contains => (
            vec![if is_list { item.clone() } else { key }],
            vec![Ty::Bool],
        ),
        Operation::Get if !is_set => (vec![key], vec![item, Ty::Bool]),
        Operation::First | Operation::Last if is_list => (vec![], vec![item, Ty::Bool]),
        Operation::Find if is_list => (vec![item], vec![Ty::Int, Ty::Bool]),
        Operation::Reverse if is_list => (vec![], vec![whole]),
        Operation::Sort if is_list && ordered => (vec![], vec![whole]),
        Operation::Slice if is_list => (vec![Ty::Int, Ty::Int], vec![whole]),
        Operation::Shuffle if is_list => (vec![Ty::Int], vec![whole]),
        Operation::Concatenate if is_list => (vec![whole.clone()], vec![whole]),
        Operation::Join if is_list && of_text => (vec![Ty::Text], vec![Ty::Text]),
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
        Operation::Items | Operation::Keys if is_set == (op == Operation::Items) && !is_list => {
            (vec![], vec![Ty::List(Box::new(key))])
        }
        Operation::Values if !is_list && !is_set => (vec![], vec![Ty::List(Box::new(item))]),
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
