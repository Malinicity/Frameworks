//! Reads of a collection that is a constant need no collection.
//!
//! A literal set or list that is only asked whether it contains something, or
//! how long it is, is rebuilt on every arrival if it is emitted as a value:
//! the loop `until counter is in {1000000}` would allocate on each turn. Such
//! a read is total and cannot fault, so it is emitted as the comparison it
//! stands for and the collection is never built.

use super::names::Names;
use super::ty;
use crate::ir::{Atom, Const, Function, LocalId, Program, Role, Rvalue, Stmt, Ty};
use crate::live::{atoms_of, term_atoms};
use crate::native::{Act, Native, Slot};
use std::collections::BTreeMap;
use visual::graph::Operation;
use visual::semantic::NativeSort;

/// The temporaries of `function` that hold a constant collection read only by
/// `Contains` or `Length`, with their items.
pub(super) fn constants(function: &Function) -> BTreeMap<LocalId, Vec<Const>> {
    let mut held: BTreeMap<LocalId, Vec<Const>> = BTreeMap::new();
    let mut uses: BTreeMap<LocalId, usize> = BTreeMap::new();
    let mut reads: BTreeMap<LocalId, usize> = BTreeMap::new();
    for block in &function.blocks {
        for stmt in &block.stmts {
            if let Stmt::Assign {
                dst,
                value: Rvalue::Const(Const::Set(_, items) | Const::List(_, items)),
                ..
            } = stmt
                && comparable(items)
            {
                held.insert(*dst, items.clone());
            }
            for atom in atoms_of(stmt) {
                if let Atom::Local(id) = atom {
                    *uses.entry(id).or_default() += 1;
                }
            }
            if let Stmt::Collect {
                op: Operation::Contains | Operation::Length,
                args,
                ..
            } = stmt
                && let Some(Atom::Local(id)) = args.first()
            {
                *reads.entry(*id).or_default() += 1;
            }
        }
        for atom in term_atoms(&block.term) {
            if let Atom::Local(id) = atom {
                *uses.entry(id).or_default() += 1;
            }
        }
        // What a wait hands on is read too: such a set is built, not folded.
        for id in crate::live::captured(&block.term) {
            *uses.entry(id).or_default() += 1;
        }
    }
    let defined = |id: &LocalId| {
        let local = function.local(*id);
        let temp = local.is_some_and(|held| held.role == Role::Temp);
        let once = function
            .blocks
            .iter()
            .flat_map(|block| &block.stmts)
            .filter(|stmt| crate::live::defs_of(stmt).contains(id))
            .count();
        temp && once == 1
    };
    held.retain(|id, _| uses.get(id) == Some(&1) && reads.get(id) == Some(&1) && defined(id));
    held
}

/// Items that are compared by value with a plain `==`.
fn comparable(items: &[Const]) -> bool {
    items
        .iter()
        .all(|item| matches!(item, Const::Int(_) | Const::Bool(_) | Const::Case(_, _)))
}

/// `probe` is in `items`.
pub(super) fn contains(names: &Names<'_>, items: &[Const], probe: &str) -> String {
    if items.is_empty() {
        return String::from("false");
    }
    let each: Vec<String> = items.iter().map(|item| ty::constant(names, item)).collect();
    ["[", &each.join(", "), "].contains(", probe, ")"].concat()
}

/// How many distinct items a literal collection holds. Sets keep one of each;
/// lists keep every one.
pub(super) fn length(items: &[Const], set: bool) -> usize {
    if !set {
        return items.len();
    }
    let mut seen: Vec<&Const> = Vec::new();
    for item in items {
        if !seen.contains(&item) {
            seen.push(item);
        }
    }
    seen.len()
}

/// A temporary that holds one text of the source.
pub(super) struct Text {
    pub literal: String,
    /// Whether all that reads it gives it to the engine, which takes the one
    /// it keeps: the text of the program is then not built.
    pub unbuilt: bool,
}

/// Whether what `slot` of `what` takes is given to the engine as its own text.
/// The methods of value types take what the program holds.
pub(super) fn is_given(program: &Program, what: &Native, slot: &Slot) -> bool {
    let owner = program.native(what.owner);
    let engine = owner.is_some_and(|owner| owner.sort != NativeSort::Builtin);
    engine && slot.ty == Ty::Text && !matches!(what.act, Act::Read { .. })
}

/// The temporaries of `function` that hold one constant text.
pub(super) fn texts(program: &Program, function: &Function) -> BTreeMap<LocalId, Text> {
    let mut defined: BTreeMap<LocalId, usize> = BTreeMap::new();
    let mut held: BTreeMap<LocalId, &str> = BTreeMap::new();
    let mut uses: BTreeMap<LocalId, usize> = BTreeMap::new();
    let mut given: BTreeMap<LocalId, usize> = BTreeMap::new();
    let counted = |counts: &mut BTreeMap<LocalId, usize>, atom: Atom| {
        if let Atom::Local(id) = atom {
            *counts.entry(id).or_default() += 1;
        }
    };
    for block in &function.blocks {
        for stmt in &block.stmts {
            for id in crate::live::defs_of(stmt) {
                *defined.entry(id).or_default() += 1;
            }
            if let Stmt::Assign {
                dst,
                value: Rvalue::Const(Const::Text(text)),
                ..
            } = stmt
            {
                held.insert(*dst, text);
            }
            for atom in atoms_of(stmt) {
                counted(&mut uses, atom);
            }
            if let Stmt::Native { what, args, .. } = stmt {
                for (slot, atom) in what.args.iter().zip(args) {
                    if let Some(atom) = atom.filter(|_| is_given(program, what, slot)) {
                        counted(&mut given, atom);
                    }
                }
            }
        }
        for atom in term_atoms(&block.term) {
            counted(&mut uses, atom);
        }
        for id in crate::live::captured(&block.term) {
            *uses.entry(id).or_default() += 1;
        }
    }
    let temps = held.into_iter().filter(|(id, _)| {
        let local = function.local(*id);
        local.is_some_and(|held| held.role == Role::Temp) && defined.get(id) == Some(&1)
    });
    let texts = temps.map(|(id, literal)| {
        let unbuilt = uses
            .get(&id)
            .is_some_and(|uses| given.get(&id) == Some(uses));
        let literal = String::from(literal);
        (id, Text { literal, unbuilt })
    });
    texts.collect()
}
