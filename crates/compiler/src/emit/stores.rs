//! What a function writes, what it reads, and which variables need `mut`.
//!
//! Generated code is built with warnings as errors, so it may not hold a
//! store that nothing reads, a variable that is never read, a binding that is
//! not assigned twice but is declared `mut`, or a parameter nobody uses. All
//! of that is decided here once, from the verified body, and the writer only
//! follows the plan.

use super::fuse::{self, Push};
use super::lend::Lent;
use crate::ir::{BlockId, Function, LocalId, Program, Rvalue, Stmt, Term};
use crate::limits::{DATA, Left};
use crate::live::{Live, Set, Skip, atoms_of, captured, defs_of, term_atoms};
use crate::refusal::Refusal;
use crate::structure::successors;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Plan {
    pub live: Live,
    /// Statements that write nothing anybody reads and cannot fault.
    pub skip: Skip,
    /// Appends written as a push, by block and position.
    pub pushes: BTreeMap<(BlockId, usize), Push>,
    /// Locals some emitted statement assigns.
    pub stored: BTreeSet<LocalId>,
    /// Locals some emitted statement or terminator reads.
    pub read: BTreeSet<LocalId>,
    /// Locals that may already hold a value when they are written again, or
    /// that a push changes in place.
    pub mutable: BTreeSet<LocalId>,
    /// Temporaries without a local, borrowed where they are read.
    pub lent: Lent,
}

/// Whether the value can fault, so that it has to run even if nobody reads
/// what it makes.
const fn can_fault(value: &Rvalue) -> bool {
    matches!(
        value,
        Rvalue::Int(..)
            | Rvalue::Float(..)
            | Rvalue::DivideOr(..)
            | Rvalue::ToInt(..)
            | Rvalue::Turns(..)
            | Rvalue::Member(..)
    )
}

fn removable(stmt: &Stmt, after: &Set, folded: &BTreeMap<LocalId, Vec<crate::ir::Const>>) -> bool {
    match stmt {
        Stmt::Assign { dst, value, .. } => {
            !folded.contains_key(dst) && !after.contains(dst) && !can_fault(value)
        }
        Stmt::Collect { dsts, .. } => dsts.iter().flatten().all(|dst| !after.contains(dst)),
        _ => false,
    }
}

/// The locals live after statement `at` of `id`, or `none` when it is not there.
fn after_of<'a>(live: &'a Live, id: BlockId, at: usize, none: &'a Set) -> &'a Set {
    match live.after(id, at) {
        Some(found) => found,
        None => none,
    }
}

/// The blocks that execution can reach from the entry, in index order.
fn reachable(function: &Function) -> BTreeSet<BlockId> {
    let mut seen = BTreeSet::new();
    let mut pending = vec![function.entry];
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        if let Some(block) = function.block(id) {
            pending.extend(successors(&block.term));
        }
    }
    seen
}

impl Plan {
    pub fn of(
        program: &Program,
        function: &Function,
        folded: &BTreeMap<LocalId, Vec<crate::ir::Const>>,
    ) -> Result<Self, Refusal> {
        let reach = reachable(function);
        let mut skip = Skip::new();
        // One bound for every pass this plan makes over the function.
        let mut data = Left(DATA);
        let mut live = Live::within(function, &skip, &mut data)?;
        loop {
            let mut grew = false;
            for (number, block) in function.blocks.iter().enumerate() {
                let id = BlockId(crate::origin::number(number));
                if !reach.contains(&id) {
                    continue;
                }
                for (at, stmt) in block.stmts.iter().enumerate() {
                    let Some(after) = live.after(id, at) else {
                        continue;
                    };
                    if !skip.contains(&(id, at)) && removable(stmt, after, folded) {
                        skip.insert((id, at));
                        grew = true;
                    }
                }
            }
            if !grew {
                break;
            }
            live = Live::within(function, &skip, &mut data)?;
        }
        // Lending has a bound of its own: without room it only lends less.
        let lent = Lent::of(program, function, &skip, &mut Left(DATA));
        if !lent.is_empty() {
            // What a statement borrows from has to be there still.
            let reads = lent.reads(function, &skip);
            live = Live::lending(function, &skip, &reads, &mut data)?;
        }
        let mut plan = Self {
            live,
            skip,
            pushes: BTreeMap::new(),
            stored: BTreeSet::new(),
            read: BTreeSet::new(),
            mutable: BTreeSet::new(),
            lent,
        };
        plan.collect(function, &reach, folded);
        plan.mutations(function, &reach);
        for id in plan.lent.ids() {
            plan.stored.remove(&id);
            plan.read.remove(&id);
        }
        Ok(plan)
    }

    /// Which statements are pushes, and what the emitted ones store and read.
    fn collect(
        &mut self,
        function: &Function,
        reach: &BTreeSet<BlockId>,
        folded: &BTreeMap<LocalId, Vec<crate::ir::Const>>,
    ) {
        let none = Set::new();
        for (number, block) in function.blocks.iter().enumerate() {
            let id = BlockId(crate::origin::number(number));
            if !reach.contains(&id) {
                continue;
            }
            for atom in term_atoms(&block.term) {
                self.read.extend(crate::live::local_of(atom));
            }
            // A method checks its receiver after it calls or emits.
            let leaves = |stmt: &Stmt| match stmt {
                Stmt::Call { .. } | Stmt::Emit { .. } => true,
                Stmt::Native { what, .. } => !what.reads,
                Stmt::Serve { what, .. } => what.yields(),
                _ => false,
            };
            if function.owner.is_some() && block.stmts.iter().any(leaves) {
                self.read.extend(function.params.first().copied());
            }
            self.read.extend(captured(&block.term));
            if matches!(block.term, Term::Wait { .. }) {
                self.read.extend(function.params.first().copied());
            }
            let mut at = 0;
            while let Some(stmt) = block.stmts.get(at) {
                let after_next = after_of(&self.live, id, at + 1, &none);
                let free = !self.skip.contains(&(id, at)) && !self.skip.contains(&(id, at + 1));
                if free && let Some(push) = fuse::pair(&block.stmts, at, after_next) {
                    self.read
                        .extend(atoms_of(stmt).into_iter().filter_map(crate::live::local_of));
                    self.pushes.insert((id, at), push);
                    at += 2;
                    continue;
                }
                if !self.skip.contains(&(id, at)) {
                    self.read
                        .extend(atoms_of(stmt).into_iter().filter_map(crate::live::local_of));
                    let after = after_of(&self.live, id, at, &none);
                    for def in defs_of(stmt) {
                        if after.contains(&def) && !folded.contains_key(&def) {
                            self.stored.insert(def);
                        }
                    }
                }
                at += 1;
            }
        }
    }

    /// A forward pass over what may have been assigned on the way to each
    /// block: a store to a local that may already hold a value needs `mut`,
    /// and so does the list a push grows.
    fn mutations(&mut self, function: &Function, reach: &BTreeSet<BlockId>) {
        let params: Set = function.params.iter().copied().collect();
        let mut entry: BTreeMap<BlockId, Set> = BTreeMap::new();
        entry.insert(function.entry, params);
        let mut changed = true;
        while changed {
            changed = false;
            for (number, block) in function.blocks.iter().enumerate() {
                let id = BlockId(crate::origin::number(number));
                if !reach.contains(&id) {
                    continue;
                }
                let mut held = entry.get(&id).map_or_else(Set::new, Clone::clone);
                let mut at = 0;
                while let Some(stmt) = block.stmts.get(at) {
                    if let Some(push) = self.pushes.get(&(id, at)) {
                        self.mutable.insert(push.list);
                        at += 2;
                        continue;
                    }
                    if !self.skip.contains(&(id, at)) {
                        let after = after_of(&self.live, id, at, &Set::new()).clone();
                        for def in defs_of(stmt) {
                            if !after.contains(&def) {
                                continue;
                            }
                            if held.contains(&def) {
                                self.mutable.insert(def);
                            }
                            held.insert(def);
                        }
                    }
                    at += 1;
                }
                for next in successors(&block.term) {
                    let into = entry.entry(next).or_default();
                    let before = into.len();
                    into.extend(held.iter().copied());
                    changed |= into.len() != before;
                }
            }
        }
    }
}
