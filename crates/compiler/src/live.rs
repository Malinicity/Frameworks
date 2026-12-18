//! Which locals are still needed after each statement.
//!
//! The emitted code moves a value into its last reader and copies it for any
//! earlier one, so no value is duplicated unless something reads it again.
//! "Read again" is a property of every path that follows, which is a backward
//! dataflow over the blocks of the function.

use crate::ir::{Atom, Awaited, BlockId, Function, LocalId, Rvalue, Stmt, Term};
use crate::refusal::Refusal;
use crate::structure::successors;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type Set = BTreeSet<LocalId>;

/// Statements that emit nothing, by block and position: a store nobody reads.
pub(crate) type Skip = BTreeSet<(BlockId, usize)>;

pub(crate) struct Live {
    /// Per block, the locals live when execution arrives at it.
    entry: BTreeMap<BlockId, Set>,
    /// Per block, the locals live after each statement, in statement order.
    after: BTreeMap<BlockId, Vec<Set>>,
}

pub(crate) fn atoms_of(stmt: &Stmt) -> Vec<Atom> {
    match stmt {
        Stmt::Assign { value, .. } => match value {
            Rvalue::Const(_) => Vec::new(),
            Rvalue::Use(atom)
            | Rvalue::ToFloat(atom)
            | Rvalue::ToInt(_, atom)
            | Rvalue::Not(atom)
            | Rvalue::Field(_, _, atom) => vec![*atom],
            Rvalue::DivideOr(left, right, fallback) => vec![*left, *right, *fallback],
            Rvalue::Int(_, left, right)
            | Rvalue::Float(_, left, right)
            | Rvalue::Compare(_, left, right)
            | Rvalue::EnumEqual(left, right)
            | Rvalue::With(_, _, left, right) => vec![*left, *right],
            Rvalue::Make(_, fields) => fields.clone(),
            Rvalue::Member(_, _, receiver) => vec![*receiver],
        },
        Stmt::Collect { args, .. } | Stmt::Call { args, .. } => args.clone(),
        Stmt::Print { text, .. } => vec![*text],
        Stmt::SetMember {
            receiver, value, ..
        } => vec![*receiver, *value],
        Stmt::Emit { receiver, args, .. } => {
            let mut all = vec![*receiver];
            all.extend(args.iter().copied());
            all
        }
        Stmt::CancelWaits { receiver, .. } => vec![*receiver],
    }
}

pub(crate) fn defs_of(stmt: &Stmt) -> Vec<LocalId> {
    match stmt {
        Stmt::Assign { dst, .. } => vec![*dst],
        Stmt::Collect { dsts, .. } => dsts.iter().flatten().copied().collect(),
        Stmt::Call { dsts, .. } => dsts.iter().flatten().copied().collect(),
        Stmt::Print { .. }
        | Stmt::SetMember { .. }
        | Stmt::Emit { .. }
        | Stmt::CancelWaits { .. } => Vec::new(),
    }
}

fn locals(atoms: &[Atom]) -> impl Iterator<Item = LocalId> + '_ {
    atoms.iter().filter_map(|atom| match atom {
        Atom::Local(id) => Some(*id),
        _ => None,
    })
}

pub(crate) fn term_atoms(term: &Term) -> Vec<Atom> {
    match term {
        Term::Goto(_) => Vec::new(),
        Term::Branch { condition, .. } => vec![*condition],
        Term::Switch { value, .. } => vec![*value],
        Term::Return(results) => results.clone(),
        Term::Wait {
            awaited: Awaited::Time(seconds),
            ..
        } => vec![*seconds],
        Term::Wait { .. } => Vec::new(),
    }
}

impl Live {
    pub fn of(function: &Function) -> Result<Self, Refusal> {
        Self::without(function, &Skip::new())
    }

    /// The same, as if the statements in `skip` were not there.
    pub fn without(function: &Function, skip: &Skip) -> Result<Self, Refusal> {
        let mut live_in: BTreeMap<BlockId, Set> = BTreeMap::new();
        let mut changed = true;
        while changed {
            changed = false;
            for (number, block) in function.blocks.iter().enumerate() {
                let id = BlockId(crate::origin::number(number));
                let mut live = Self::out(&live_in, &block.term);
                Self::walk(id, block, skip, &mut live, &mut Vec::new());
                if live_in.get(&id) != Some(&live) {
                    live_in.insert(id, live);
                    changed = true;
                }
            }
        }
        let mut after = BTreeMap::new();
        for (number, block) in function.blocks.iter().enumerate() {
            let id = BlockId(crate::origin::number(number));
            let mut live = Self::out(&live_in, &block.term);
            let mut sets = Vec::new();
            Self::walk(id, block, skip, &mut live, &mut sets);
            sets.reverse();
            after.insert(id, sets);
        }
        Ok(Self {
            entry: live_in,
            after,
        })
    }

    fn out(live_in: &BTreeMap<BlockId, Set>, term: &Term) -> Set {
        let mut out = Set::new();
        for next in successors(term) {
            if let Some(found) = live_in.get(&next) {
                out.extend(found.iter().copied());
            }
        }
        out
    }

    /// Step backward over a block from the live-out set `live`, collecting
    /// the set live after each statement (last statement first).
    fn walk(
        id: BlockId,
        block: &crate::ir::Block,
        skip: &Skip,
        live: &mut Set,
        sets: &mut Vec<Set>,
    ) {
        live.extend(locals(&term_atoms(&block.term)));
        live.extend(captured(&block.term));
        for (at, stmt) in block.stmts.iter().enumerate().rev() {
            sets.push(live.clone());
            if skip.contains(&(id, at)) {
                continue;
            }
            for def in defs_of(stmt) {
                live.remove(&def);
            }
            live.extend(locals(&atoms_of(stmt)));
        }
    }

    pub fn entry(&self, block: BlockId) -> Option<&Set> {
        self.entry.get(&block)
    }

    /// The locals live after statement `index` of `block`.
    pub fn after(&self, block: BlockId, index: usize) -> Option<&Set> {
        self.after.get(&block)?.get(index)
    }
}

/// The locals a wait hands to the function that continues it: they are read
/// when the activation suspends, so they stay live up to it.
pub(crate) fn captured(term: &Term) -> Vec<LocalId> {
    match term {
        Term::Wait { captured, .. } => captured.clone(),
        _ => Vec::new(),
    }
}

/// The local an atom reads, if it reads one.
pub(crate) fn local_of(atom: Atom) -> Option<LocalId> {
    match atom {
        Atom::Local(id) => Some(id),
        _ => None,
    }
}
