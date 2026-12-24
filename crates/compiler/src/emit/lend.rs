//! Values that are lent to their readers instead of copied out.
//!
//! A field or an element read out of a variable is a temporary of the typed
//! program, and copying it copies all it holds. Where such a temporary owns
//! memory of the heap, every statement that reads it only looks at it, and
//! nothing between the read and any of them can change what it was read from,
//! it gets no local: each reader borrows it again, for that one statement.
//! Anything else keeps its copy, so a value is always the one there was when
//! its node was worked out.

use crate::ir::{Atom, BlockId, Function, LocalId, Program, Qual, Role, Rvalue, Stmt, Ty};
use crate::limits::Left;
use crate::live::{Set, Skip, atoms_of, captured, defs_of, local_of, term_atoms};
use crate::structure::successors;
use std::collections::{BTreeMap, BTreeSet};
use visual::graph::Operation;

/// The most borrows one is reached through: each reader writes all of them.
const DEEPEST: usize = 16;

/// The place of a statement: its block and its position there.
pub(super) type Place = (BlockId, usize);

/// What a lent temporary is borrowed from.
struct Loan {
    /// The statements that would have given it its value: one, or the two that
    /// a loop takes the same item by.
    defs: Vec<Place>,
    /// The locals that have a value of their own and are needed to borrow it.
    leaves: Set,
    /// The lent temporaries it is borrowed through, the nearest last.
    through: Vec<LocalId>,
    /// It is reached through an object, which other code can write.
    shared: bool,
}

/// The lent temporaries of one function.
#[derive(Default)]
pub(super) struct Lent {
    loans: BTreeMap<LocalId, Loan>,
}

impl Lent {
    pub fn contains(&self, id: LocalId) -> bool {
        self.loans.contains_key(&id)
    }

    pub fn is_empty(&self) -> bool {
        self.loans.is_empty()
    }

    pub fn ids(&self) -> impl Iterator<Item = LocalId> + '_ {
        self.loans.keys().copied()
    }

    /// A statement that would have given `id` its value. All of them read it
    /// the same way.
    pub fn def(&self, id: LocalId) -> Option<Place> {
        self.loans.get(&id)?.defs.first().copied()
    }

    /// Whether the statement at `place` would have given `id` its value.
    pub fn is_def(&self, id: LocalId, place: Place) -> bool {
        self.loans
            .get(&id)
            .is_some_and(|loan| loan.defs.contains(&place))
    }

    /// What has to be borrowed, in this order, before `id` can be.
    pub fn through(&self, id: LocalId) -> &[LocalId] {
        self.loans.get(&id).map_or(&[], |loan| &loan.through)
    }

    /// The locals each statement that borrows reads without naming them.
    pub fn reads(&self, function: &Function, skip: &Skip) -> BTreeMap<Place, Set> {
        let mut reads: BTreeMap<Place, Set> = BTreeMap::new();
        for (place, stmt) in statements(function) {
            if skip.contains(&place) {
                continue;
            }
            let atoms = atoms_of(stmt).into_iter().filter_map(local_of);
            for loan in atoms.filter_map(|id| self.loans.get(&id)) {
                reads.entry(place).or_default().extend(&loan.leaves);
            }
        }
        reads
    }

    /// The temporaries of `function` that can be lent. What cannot be shown to
    /// be safe within `data` is copied.
    pub fn of(program: &Program, function: &Function, skip: &Skip, data: &mut Left) -> Self {
        let uses = Uses::of(function, skip);
        let mut lent = Self::default();
        for (number, local) in function.locals.iter().enumerate() {
            let id = LocalId(crate::origin::number(number));
            if local.role != Role::Temp
                || function.params.contains(&id)
                || uses.kept.contains(&id)
                || !owns_heap(program, &local.ty, &mut BTreeSet::new())
            {
                continue;
            }
            let defs = uses.defs.get(&id).map_or(&[][..], Vec::as_slice);
            if defs.iter().any(|def| skip.contains(def)) || !read_alike(function, defs) {
                continue;
            }
            let readers = uses.readers.get(&id).map_or(&[][..], Vec::as_slice);
            let first = defs.first().and_then(|def| statement_at(function, *def));
            let loan = first.and_then(|stmt| lent.borrowed(&uses, (id, stmt, defs), readers));
            let Some(loan) = loan else {
                continue;
            };
            let only_looked_at = readers.iter().all(|place| {
                statement_at(function, *place).is_some_and(|stmt| {
                    let looked = looked_at(stmt);
                    let atoms = atoms_of(stmt);
                    atoms
                        .iter()
                        .enumerate()
                        .all(|(at, atom)| *atom != Atom::Local(id) || looked.contains(&at))
                })
            });
            if only_looked_at && undisturbed(function, skip, (id, &loan), readers, data) {
                lent.loans.insert(id, loan);
            }
        }
        lent
    }

    /// How `stmt` would lend `id`, when it reads it out of something.
    fn borrowed(
        &self,
        uses: &Uses,
        (id, stmt, defs): (LocalId, &Stmt, &[Place]),
        readers: &[Place],
    ) -> Option<Loan> {
        // Only a lookup is still worked out when nothing reads what it gives:
        // it says whether it found it, or faults.
        let mut lookup = false;
        let (from, index) = match stmt {
            Stmt::Assign { value, .. } => match value {
                Rvalue::Member(_, _, receiver) => (*receiver, None),
                Rvalue::Field(_, _, whole) => (*whole, None),
                Rvalue::Item(list, place) => {
                    lookup = true;
                    (*list, Some(*place))
                }
                _ => return None,
            },
            Stmt::Collect {
                dsts,
                op: Operation::Get | Operation::First | Operation::Last,
                ty: Ty::List(_) | Ty::Map(..),
                args,
                ..
            } if dsts.first() == Some(&Some(id)) => {
                lookup = true;
                (*args.first()?, args.get(1).copied())
            }
            _ => return None,
        };
        if readers.is_empty() && !lookup {
            return None;
        }
        let object = matches!(
            stmt,
            Stmt::Assign {
                value: Rvalue::Member(..),
                ..
            }
        );
        let mut loan = Loan {
            defs: defs.to_vec(),
            leaves: Set::new(),
            through: Vec::new(),
            shared: object,
        };
        // What is looked up with may be lent as well as what is looked into.
        for used in [Some(from), index].into_iter().flatten() {
            let Some(used) = local_of(used) else {
                continue;
            };
            match self.loans.get(&used) {
                Some(parent) => {
                    loan.leaves.extend(&parent.leaves);
                    loan.through.extend(&parent.through);
                    loan.through.push(used);
                    loan.shared |= parent.shared;
                }
                // One that is decided after this one could be lent too, and
                // would then not be there to borrow from.
                None if used > id && uses.defs.contains_key(&used) => return None,
                None => {
                    loan.leaves.insert(used);
                }
            }
        }
        (loan.through.len() <= DEEPEST).then_some(loan)
    }
}

/// Where each local is written and read.
struct Uses {
    defs: BTreeMap<LocalId, Vec<Place>>,
    readers: BTreeMap<LocalId, Vec<Place>>,
    /// Read where a value has to be there: at the end of a block.
    kept: Set,
}

impl Uses {
    fn of(function: &Function, skip: &Skip) -> Self {
        let mut uses = Self {
            defs: BTreeMap::new(),
            readers: BTreeMap::new(),
            kept: Set::new(),
        };
        for (place, stmt) in statements(function) {
            for id in defs_of(stmt) {
                uses.defs.entry(id).or_default().push(place);
            }
            if skip.contains(&place) {
                continue;
            }
            let atoms: Set = atoms_of(stmt).into_iter().filter_map(local_of).collect();
            for id in atoms {
                uses.readers.entry(id).or_default().push(place);
            }
        }
        for block in &function.blocks {
            let atoms = term_atoms(&block.term).into_iter().filter_map(local_of);
            uses.kept.extend(atoms.chain(captured(&block.term)));
        }
        uses
    }
}

fn statements(function: &Function) -> impl Iterator<Item = (Place, &Stmt)> {
    let blocks = function.blocks.iter().enumerate();
    blocks.flat_map(|(number, block)| {
        let id = BlockId(crate::origin::number(number));
        let stmts = block.stmts.iter().enumerate();
        stmts.map(move |(at, stmt)| ((id, at), stmt))
    })
}

pub(super) fn statement_at(function: &Function, (block, at): Place) -> Option<&Stmt> {
    function.block(block)?.stmts.get(at)
}

/// The positions, among what `stmt` reads, of what it only looks at while it
/// runs nothing but the support code.
fn looked_at(stmt: &Stmt) -> Vec<usize> {
    match stmt {
        Stmt::Assign { value, .. } => match value {
            Rvalue::Field(..) | Rvalue::Item(..) => vec![0],
            Rvalue::Same(..) => vec![0, 1],
            _ => Vec::new(),
        },
        // What shows an object asks the object, which can run anything.
        Stmt::Collect {
            op: Operation::Show,
            ..
        } => Vec::new(),
        Stmt::Collect { op, ty, args, .. } => {
            super::collect::seen(*op, *ty == Ty::Text, args.len())
        }
        _ => Vec::new(),
    }
}

/// Whether running `stmt` can write an object: anything but a value worked
/// out by the graph itself.
fn leaves_graph(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::Assign { .. } => false,
        Stmt::Collect { op, .. } => *op == Operation::Show,
        _ => true,
    }
}

/// Whether, after `stmt`, `loan` may no longer give what it gave.
fn disturbs(function: &Function, stmt: &Stmt, loan: &Loan) -> bool {
    if loan.shared && leaves_graph(stmt) {
        return true;
    }
    let written = defs_of(stmt);
    let watched = loan.leaves.iter().chain(&loan.through);
    if watched.into_iter().any(|id| written.contains(id)) {
        return true;
    }
    // A local taken by value here would have to be copied to stay.
    let looked = looked_at(stmt);
    atoms_of(stmt).iter().enumerate().any(|(at, atom)| {
        let Atom::Local(id) = atom else {
            return false;
        };
        let plain = function.local(*id).is_some_and(|held| held.ty.is_plain());
        !plain && !looked.contains(&at) && loan.leaves.contains(id)
    })
}

/// Whether `defs` give their value in one same way: there is one of them, or
/// all of them take the item at the same place of the same list.
fn read_alike(function: &Function, defs: &[Place]) -> bool {
    let value = |place: &Place| match statement_at(function, *place) {
        Some(Stmt::Assign { value, .. }) => Some(value),
        _ => None,
    };
    match defs {
        [] => false,
        [_] => true,
        [first, rest @ ..] => {
            let first = value(first);
            matches!(first, Some(Rvalue::Item(..))) && rest.iter().all(|def| value(def) == first)
        }
    }
}

/// Whether no path from where `id` is read to one of its `readers` disturbs it.
fn undisturbed(
    function: &Function,
    skip: &Skip,
    (id, loan): (LocalId, &Loan),
    readers: &[Place],
    data: &mut Left,
) -> bool {
    if readers.is_empty() {
        return true;
    }
    // Readers in the same block are reached only by running down it.
    let last = match loan.defs.as_slice() {
        [(home, from)] => readers
            .iter()
            .all(|(block, at)| block == home && at > from)
            .then(|| readers.iter().map(|(_, at)| *at).max())
            .flatten(),
        _ => None,
    };
    let after = |(block, at): &Place| (*block, at.saturating_add(1), false);
    let mut pending: Vec<_> = loan.defs.iter().map(after).collect();
    let mut seen = BTreeSet::new();
    while let Some((number, start, mut disturbed)) = pending.pop() {
        let Some(block) = function.block(number) else {
            return false;
        };
        let mut again = false;
        for (at, stmt) in block.stmts.iter().enumerate().skip(start) {
            if !data.take(1) {
                return false;
            }
            if loan.defs.contains(&(number, at)) {
                again = true;
                break;
            }
            if skip.contains(&(number, at)) {
                continue;
            }
            if disturbed && atoms_of(stmt).contains(&Atom::Local(id)) {
                return false;
            }
            if last == Some(at) {
                return true;
            }
            disturbed |= disturbs(function, stmt, loan);
        }
        if again {
            continue;
        }
        for next in successors(&block.term) {
            if seen.insert((next, disturbed)) {
                pending.push((next, 0, disturbed));
            }
        }
    }
    true
}

/// Whether copying a value of `ty` asks the heap for memory.
fn owns_heap(program: &Program, ty: &Ty, inside: &mut BTreeSet<Qual>) -> bool {
    match ty {
        Ty::Text | Ty::List(_) | Ty::Set(_) | Ty::Map(..) | Ty::Stored(_) => true,
        Ty::Maybe(held) => owns_heap(program, held, inside),
        // One met again has been looked through, or is being.
        Ty::Struct(of) => {
            inside.insert(*of)
                && program.structure(*of).is_some_and(|held| {
                    let mut fields = held.fields.iter();
                    fields.any(|field| owns_heap(program, &field.ty, inside))
                })
        }
        _ => false,
    }
}
