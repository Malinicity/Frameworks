//! The values that loops and gates of several outputs are made of.

use super::{atom_ty, bad, expect};
use crate::ir::{Atom, Function, Rvalue, Ty};
use crate::refusal::Refusal;
use visual::graph::Builtin;

pub(super) fn value(function: &Function, value: &Rvalue) -> Result<Ty, Refusal> {
    let whole = |atom: &Atom| expect(function, *atom, &Ty::Int);
    match value {
        Rvalue::Item(list, place) => {
            whole(place)?;
            match atom_ty(function, *list)? {
                Ty::List(held) => Ok(*held),
                _ => Err(bad("an item of what is not a list")),
            }
        }
        Rvalue::Arrange(list, keys) => {
            let held = atom_ty(function, *list)?;
            match (&held, atom_ty(function, *keys)?) {
                (Ty::List(_), Ty::List(key)) if matches!(*key, Ty::Int | Ty::Float | Ty::Text) => {
                    Ok(held)
                }
                _ => Err(bad("an order by what has none")),
            }
        }
        Rvalue::Callable(object, _) => match atom_ty(function, *object)? {
            Ty::Object(..) => Ok(Ty::Builtin(Builtin::Callable)),
            _ => Err(bad("a function of something else")),
        },
        Rvalue::Turns(first, last, step) => {
            [first, last, step].into_iter().try_for_each(whole)?;
            Ok(Ty::Int)
        }
        Rvalue::Route(_, [state, again, random, start, seed]) => {
            [state, start, seed].into_iter().try_for_each(whole)?;
            expect(function, *again, &Ty::Bool)?;
            expect(function, *random, &Ty::Bool)?;
            Ok(Ty::Int)
        }
        Rvalue::Routed(state) => {
            whole(state)?;
            Ok(Ty::Int)
        }
        _ => Err(bad("a value of another kind")),
    }
}
