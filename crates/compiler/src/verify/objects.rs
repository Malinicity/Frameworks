//! Which classes an object may be taken for.

use super::{atom_ty, bad};
use crate::ir::{Atom, Function, Program, Qual, Ty};
use crate::refusal::Refusal;
use visual::semantic::Holding;

/// `atom` refers to an instance of `class`.
pub(super) fn instance(
    program: &Program,
    function: &Function,
    atom: Atom,
    class: Qual,
) -> Result<(), Refusal> {
    match atom_ty(function, atom)? {
        Ty::Object(held, _) if held == class || program.inherits(held, class) => Ok(()),
        _ => Err(bad("an object of another class")),
    }
}

pub(super) fn recast(program: &Program, from: &Ty, to: &Ty) -> Result<(), Refusal> {
    match (from, to) {
        (Ty::Object(sub, held), Ty::Object(of, wanted))
            if program.inherits(*sub, *of) && (held == wanted || *wanted == Holding::Identity) =>
        {
            Ok(())
        }
        // Back to the class it was asked about, which its use checks.
        (Ty::Object(of, _), Ty::Object(sub, _)) if program.inherits(*sub, *of) => Ok(()),
        (Ty::Stored(sub), Ty::Stored(of)) if program.inherits(*sub, *of) => Ok(()),
        // Weakness is how a reference is held: it is taken and dropped freely.
        (Ty::Weak(sub), Ty::Object(of, _) | Ty::Weak(of)) | (Ty::Object(sub, _), Ty::Weak(of))
            if program.inherits(*sub, *of) =>
        {
            Ok(())
        }
        // Unrelated classes meet in one that has an interface, which its use checks.
        (Ty::Object(of, _), Ty::Object(to, _))
            if [of, to]
                .iter()
                .any(|id| program.class(**id).is_some_and(|held| held.is_interface)) =>
        {
            Ok(())
        }
        _ => Err(bad("an object taken for one of an unrelated class")),
    }
}
