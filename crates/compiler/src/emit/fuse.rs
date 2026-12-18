//! A list grown where it lives: `Append` followed by `Set` of the same variable.

use super::stmt::Cx;
use super::writer::Writer;
use crate::ir::{Atom, LocalId, Rvalue, Stmt, Ty};
use crate::live::{Set, atoms_of};
use crate::origin::SiteId;
use crate::refusal::Refusal;
use visual::graph::Operation;

/// An append and the store of its result that are written as one push.
pub(super) struct Push {
    /// The variable that holds the list and keeps it.
    pub list: LocalId,
    append: SiteId,
    store: SiteId,
}

/// Whether `stmts[at]`, `stmts[at + 1]` are exactly "append to the list held
/// by a variable, then store the new list in that same variable, and nothing
/// else reads the new list". The old list is moved into the append and the
/// result moved back, so nothing observable differs: the append cannot fault,
/// and the variable holds the longer list afterwards either way.
pub(super) fn pair(stmts: &[Stmt], at: usize, live_after_set: &Set) -> Option<Push> {
    let (first, second) = (stmts.get(at)?, stmts.get(at + 1)?);
    let Stmt::Collect {
        dsts: [Some(grown), None],
        op: Operation::Append,
        ty: Ty::List(_),
        args,
        site: append,
        ..
    } = first
    else {
        return None;
    };
    let Stmt::Assign {
        dst,
        value: Rvalue::Use(Atom::Local(stored)),
        site: store,
    } = second
    else {
        return None;
    };
    let (Some(Atom::Local(list)), Some(item)) = (args.first(), args.get(1)) else {
        return None;
    };
    let item_is_list = matches!(item, Atom::Local(id) if id == list);
    if dst != list || stored != grown || live_after_set.contains(grown) || item_is_list {
        return None;
    }
    Some(Push {
        list: *list,
        append: *append,
        store: *store,
    })
}

/// The push is written as one line that stands for both nodes, so a breakpoint
/// on either stops before the list grows.
pub(super) fn write(
    w: &mut Writer,
    cx: &Cx<'_>,
    first: &Stmt,
    push: &Push,
    live_after_set: &Set,
) -> Result<(), Refusal> {
    let atoms = atoms_of(first);
    let pushed = cx.read(&atoms, 1, live_after_set);
    w.site_line(
        push.store,
        &[&cx.local(push.list), ".push(", &pushed, ");"].concat(),
    );
    w.alias_previous(push.append)
}
