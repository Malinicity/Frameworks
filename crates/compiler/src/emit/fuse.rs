//! A list grown where it lives: `Append` followed by `Set` of the same variable.

use super::stmt::Cx;
use super::writer::Writer;
use crate::ir::{Atom, Rvalue, Stmt, Ty};
use crate::live::{Set, atoms_of};
use visual::graph::Operation;

/// Emit the pair `stmts[at]`, `stmts[at + 1]` as one push when it is exactly
/// "append to the list held by a variable, then store the new list in that
/// same variable, and nothing else reads the new list". The old list is moved
/// into the append and the result moved back, so nothing observable differs:
/// the append cannot fault, and the variable holds the longer list afterwards
/// either way. The push is written on the line of the `Set`, so a breakpoint
/// on it stops before the list grows; the line of the append stands empty.
/// Returns whether the pair was emitted.
pub(super) fn append_in_place(
    w: &mut Writer,
    cx: &Cx<'_>,
    stmts: &[Stmt],
    at: usize,
    live_after_set: &Set,
) -> bool {
    let (Some(first), Some(second)) = (stmts.get(at), stmts.get(at + 1)) else {
        return false;
    };
    let Stmt::Collect {
        dsts: [Some(grown), None],
        op: Operation::Append,
        ty: Ty::List(_),
        args,
        site: append_site,
        ..
    } = first
    else {
        return false;
    };
    let Stmt::Assign {
        dst,
        value: Rvalue::Use(Atom::Local(stored)),
        site: set_site,
    } = second
    else {
        return false;
    };
    let (Some(Atom::Local(list)), Some(item)) = (args.first(), args.get(1)) else {
        return false;
    };
    let item_is_list = matches!(item, Atom::Local(id) if id == list);
    if dst != list || stored != grown || live_after_set.contains(grown) || item_is_list {
        return false;
    }
    let atoms = atoms_of(first);
    let pushed = cx.read(&atoms, 1, live_after_set);
    w.site_line(*append_site, "();");
    w.site_line(
        *set_site,
        &[&cx.local(*list), ".push(", &pushed, ");"].concat(),
    );
    true
}
