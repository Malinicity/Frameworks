//! The types an operator over a value of the engine works on.

use super::{bad, expect};
use crate::ir::{Atom, Function, Ty};
use crate::refusal::Refusal;
use visual::graph::{Builtin, DataType, Form, Operator};

/// The type of each number of a value of the engine.
pub(super) fn number_of(of: Builtin) -> Ty {
    match of.form() {
        Form::Wholes(_) => Ty::Int,
        _ => Ty::Float,
    }
}

pub(super) fn operated(
    function: &Function,
    (operator, of): (Operator, Builtin),
    args: &[Atom],
) -> Result<Ty, Refusal> {
    let right = match operator.operand(of) {
        Some(DataType::Builtin(held)) => Some(Ty::Builtin(held)),
        Some(_) => Some(number_of(of)),
        None => None,
    };
    let expected = [Some(Ty::Builtin(of)), right];
    let expected: Vec<Ty> = expected.into_iter().flatten().collect();
    if !operator.admits(of) || args.len() != expected.len() {
        return Err(bad("an operator over what it does not work on"));
    }
    for (arg, ty) in args.iter().zip(&expected) {
        expect(function, *arg, ty)?;
    }
    Ok(Ty::Builtin(operator.result(of)))
}
