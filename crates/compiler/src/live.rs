//! Which locals are still needed after each statement.
//!
//! The emitted code moves a value into its last reader and copies it for any
//! earlier one, so no value is duplicated unless something reads it again.
//! "Read again" is a property of every path that follows, which is a backward
//! dataflow over the blocks of the function.

use crate::ir::{Atom, Awaited, BlockId, Function, LocalId, Rvalue, Stmt, Term};
use crate::limits::Bound;
use crate::limits::{DATA, Left};
use crate::refusal::{Reason, Refusal};
use crate::structure::{reverse_postorder, successors};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type Set = BTreeSet<LocalId>;

/// Statements that emit nothing, by block and position: a store nobody reads.
pub(crate) type Skip = BTreeSet<(BlockId, usize)>;

/// What statements read besides their atoms, by block and position.
pub(crate) type Unnamed = BTreeMap<(BlockId, usize), Set>;

pub(crate) struct Live {
    /// Per block, the locals live when execution arrives at it.
    entry: BTreeMap<BlockId, Set>,
    /// Per block, the locals live after each statement, in statement order.
    after: BTreeMap<BlockId, Vec<Set>>,
}

pub(crate) fn atoms_of(stmt: &Stmt) -> Vec<Atom> {
    match stmt {
        Stmt::Assign { value, .. } => match value {
            Rvalue::Const(_) | Rvalue::Empty(_) => Vec::new(),
            Rvalue::Use(atom)
            | Rvalue::ToFloat(atom)
            | Rvalue::ToInt(_, atom)
            | Rvalue::Not(atom)
            | Rvalue::Recast(atom, _)
            | Rvalue::Is(_, atom)
            | Rvalue::Only(_, atom)
            | Rvalue::Field(_, _, atom)
            | Rvalue::Component(_, _, atom)
            | Rvalue::Wrap(atom)
            | Rvalue::Callable(atom, _)
            | Rvalue::Present(atom)
            | Rvalue::Routed(atom)
            | Rvalue::ReadPresent(atom) => vec![*atom],
            Rvalue::DivideOr(left, right, fallback) | Rvalue::Turns(left, right, fallback) => {
                vec![*left, *right, *fallback]
            }
            Rvalue::Route(_, args) => Vec::from(args),
            Rvalue::Int(_, left, right)
            | Rvalue::Within(_, left, right)
            | Rvalue::Float(_, left, right)
            | Rvalue::Compare(_, left, right)
            | Rvalue::EnumEqual(left, right)
            | Rvalue::Same(left, right)
            | Rvalue::Item(left, right)
            | Rvalue::Arrange(left, right)
            | Rvalue::With(_, _, left, right) => vec![*left, *right],
            Rvalue::Make(_, fields)
            | Rvalue::Compose(_, fields)
            | Rvalue::Operate(_, _, fields) => fields.clone(),
            Rvalue::Member(_, _, receiver) => vec![*receiver],
        },
        Stmt::Collect { args, .. } | Stmt::Call { args, .. } | Stmt::Serve { args, .. } => {
            args.clone()
        }
        Stmt::Print { text, .. } => vec![*text],
        Stmt::SetMember {
            receiver, value, ..
        } => vec![*receiver, *value],
        Stmt::Emit { receiver, args, .. } => {
            let mut all = vec![*receiver];
            all.extend(args.iter().copied());
            all
        }
        Stmt::Native { receiver, args, .. } => {
            let given = args.iter().flatten();
            receiver.iter().chain(given).copied().collect()
        }
        Stmt::CancelWaits { receiver, .. } => vec![*receiver],
        Stmt::Unbind { source, .. } => vec![*source],
        Stmt::Listen {
            source, receiver, ..
        } => vec![*source, *receiver],
    }
}

pub(crate) fn defs_of(stmt: &Stmt) -> Vec<LocalId> {
    match stmt {
        Stmt::Assign { dst, .. } => vec![*dst],
        Stmt::Native { dst, .. } | Stmt::Listen { dst, .. } => dst.iter().copied().collect(),
        Stmt::Collect { dsts, .. } => dsts.iter().flatten().copied().collect(),
        Stmt::Call { dsts, .. } | Stmt::Serve { dsts, .. } => {
            dsts.iter().flatten().copied().collect()
        }
        Stmt::Print { .. }
        | Stmt::Unbind { .. }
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
        Term::Fail { message, .. } => vec![*message],
        Term::Wait { awaited, .. } => match awaited {
            Awaited::Time(seconds) | Awaited::Restart(seconds) => vec![*seconds],
            Awaited::Signal { source, limit, .. } => vec![*source, *limit],
            Awaited::End { args, .. } | Awaited::Ability { args, .. } => args.clone(),
        },
    }
}

impl Live {
    pub fn of(function: &Function) -> Result<Self, Refusal> {
        Self::without(function, &Skip::new())
    }

    /// The same, as if the statements in `skip` were not there.
    pub fn without(function: &Function, skip: &Skip) -> Result<Self, Refusal> {
        Self::within(function, skip, &mut Left(DATA))
    }

    /// The same, paying for every entry of every set from `data`.
    pub fn within(function: &Function, skip: &Skip, data: &mut Left) -> Result<Self, Refusal> {
        Self::solve(function, (skip, &Unnamed::new()), None, data)
    }

    /// The same, where each statement of `also` reads those locals too without
    /// naming them: they are there after it, so that it cannot take them.
    pub fn lending(
        function: &Function,
        skip: &Skip,
        also: &Unnamed,
        data: &mut Left,
    ) -> Result<Self, Refusal> {
        Self::solve(function, (skip, also), None, data)
    }

    /// Before a handler is cut at its waits, what a later part reads is
    /// still needed at the wait that leads to it: `resumes` are the blocks
    /// each part continues from.
    pub fn before_split(function: &Function, resumes: &[BlockId]) -> Result<Self, Refusal> {
        let read = (&Skip::new(), &Unnamed::new());
        Self::solve(function, read, Some(resumes), &mut Left(DATA))
    }

    fn solve(
        function: &Function,
        read: (&Skip, &Unnamed),
        resumes: Option<&[BlockId]>,
        data: &mut Left,
    ) -> Result<Self, Refusal> {
        let mut live_in: BTreeMap<BlockId, Set> = BTreeMap::new();
        let order = settling(function)?;
        let mut changed = true;
        while changed {
            changed = false;
            for &id in &order {
                let block = function
                    .block(id)
                    .ok_or(Refusal::internal("liveness of a block that is gone"))?;
                let mut live = Self::out(&live_in, &block.term, data)?;
                Self::resumed(function, &live_in, &block.term, resumes, &mut live, data)?;
                Self::walk(id, block, read, &mut live, None, data)?;
                if live_in.get(&id) != Some(&live) {
                    live_in.insert(id, live);
                    changed = true;
                }
            }
        }
        let mut after = BTreeMap::new();
        for (number, block) in function.blocks.iter().enumerate() {
            let id = BlockId(crate::origin::number(number));
            let mut live = Self::out(&live_in, &block.term, data)?;
            Self::resumed(function, &live_in, &block.term, resumes, &mut live, data)?;
            let mut sets = Vec::new();
            Self::walk(id, block, read, &mut live, Some(&mut sets), data)?;
            sets.reverse();
            after.insert(id, sets);
        }
        Ok(Self {
            entry: live_in,
            after,
        })
    }

    fn out(live_in: &BTreeMap<BlockId, Set>, term: &Term, data: &mut Left) -> Result<Set, Refusal> {
        let mut out = Set::new();
        for next in successors(term) {
            if let Some(found) = live_in.get(&next) {
                pay(data, found.len())?;
                out.extend(found.iter().copied());
            }
        }
        Ok(out)
    }

    /// The edge a wait adds to its resume while the handler is still whole.
    fn resumed(
        function: &Function,
        live_in: &BTreeMap<BlockId, Set>,
        term: &Term,
        resumes: Option<&[BlockId]>,
        out: &mut Set,
        data: &mut Left,
    ) -> Result<(), Refusal> {
        let (Term::Wait { part, carries, .. }, Some(entries)) = (term, resumes) else {
            return Ok(());
        };
        let next = part
            .checked_sub(1)
            .and_then(|at| usize::try_from(at).ok())
            .and_then(|at| entries.get(at).copied())
            .filter(|next| function.block(*next).is_some())
            .ok_or(Refusal::internal("a wait without a resume"))?;
        if let Some(found) = live_in.get(&next) {
            pay(data, found.len())?;
            // What the wait gives is not there before it.
            let held = found.iter().filter(|local| !carries.contains(local));
            out.extend(held.copied());
        }
        Ok(())
    }

    /// Step backward over a block from the live-out set `live`, collecting
    /// into `sets`, when asked, the set live after each statement (last
    /// statement first).
    fn walk(
        id: BlockId,
        block: &crate::ir::Block,
        (skip, also): (&Skip, &Unnamed),
        live: &mut Set,
        mut sets: Option<&mut Vec<Set>>,
        data: &mut Left,
    ) -> Result<(), Refusal> {
        live.extend(locals(&term_atoms(&block.term)));
        live.extend(captured(&block.term));
        for (at, stmt) in block.stmts.iter().enumerate().rev() {
            pay(data, 1)?;
            let unnamed = also.get(&(id, at));
            live.extend(unnamed.into_iter().flatten().copied());
            if let Some(sets) = sets.as_deref_mut() {
                pay(data, live.len())?;
                sets.push(live.clone());
            }
            if skip.contains(&(id, at)) {
                continue;
            }
            for def in defs_of(stmt) {
                live.remove(&def);
            }
            live.extend(locals(&atoms_of(stmt)));
            live.extend(unnamed.into_iter().flatten().copied());
        }
        Ok(())
    }

    pub fn entry(&self, block: BlockId) -> Option<&Set> {
        self.entry.get(&block)
    }

    /// The locals live after statement `index` of `block`.
    pub fn after(&self, block: BlockId, index: usize) -> Option<&Set> {
        self.after.get(&block)?.get(index)
    }
}

/// Every block, those execution reaches with what they lead to first. A
/// backward analysis in this order settles in a few passes however long the
/// chains are; in the order the blocks were made it takes one pass per block.
fn settling(function: &Function) -> Result<Vec<BlockId>, Refusal> {
    let mut order = reverse_postorder(function)?;
    order.reverse();
    let reached: BTreeSet<BlockId> = order.iter().copied().collect();
    let every = (0..function.blocks.len()).rev();
    order.extend(
        every
            .map(|number| BlockId(crate::origin::number(number)))
            .filter(|id| !reached.contains(id)),
    );
    Ok(order)
}

fn pay(data: &mut Left, entries: usize) -> Result<(), Refusal> {
    if data.take(entries) {
        Ok(())
    } else {
        Err(Refusal::new(Reason::TooLarge(Bound::Analysis)))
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
