//! What the parts of a graph that run once for each repetition of a wait keep:
//! a text or a list the step shares among them, instead of a copy for each.

use super::ability::kept;
use crate::ir::{Function, Program, Ty, Variant};
use crate::live::{Set, defs_of};
use visual::graph::AbilityNode;

/// Whether a wait goes on at the part once for each repetition, and so shares
/// what it keeps instead of handing a copy to each.
fn repeats(part: &Function) -> bool {
    matches!(
        part.variant,
        Variant::Resume {
            by: crate::ir::Woken::Ability(AbilityNode::Repeat),
            ..
        }
    )
}

/// What the step of a part keeps, and which of it is shared.
pub(super) fn held_by(part: &Function) -> Vec<(&Ty, bool)> {
    let repeats = repeats(part);
    let held = kept(part).into_iter();
    held.map(|ty| (ty, repeats && !ty.is_plain())).collect()
}

/// The type a shared value of type `held` is kept as.
pub(super) fn shared(held: &str) -> String {
    ["std::rc::Rc<", held, ">"].concat()
}

/// The parameters of `function` that borrow what its step shares: those of a
/// repeated part that it never writes. One it writes is a value of its own.
pub(super) fn borrowed(program: &Program, function: &Function) -> Set {
    let of_ability = function
        .owner
        .is_some_and(|class| program.is_ability(class));
    if !of_ability || !repeats(function) {
        return Set::new();
    }
    let stmts = function.blocks.iter().flat_map(|block| &block.stmts);
    let written: Set = stmts.flat_map(defs_of).collect();
    let ids = function.params.iter().skip(1);
    ids.zip(held_by(function))
        .filter(|(id, (_, is_shared))| *is_shared && !written.contains(id))
        .map(|(id, _)| *id)
        .collect()
}
