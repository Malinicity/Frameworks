//! A producer first needed on a side that may not run, and needed again in the
//! same arrival, is worked out once.
//!
//! Before an arrival is lowered its demands are walked, and only a producer
//! that more than one demand reaches, one of them through a side, is
//! protected. What such a side makes of it is also left in a cell of its own. A later demand
//! looks there first and works the producer out only when the cell is empty.
//! Every cell is emptied where the arrival begins, so each pass of a loop
//! starts over, and a cell nothing looks into again is removed with every
//! other store nobody reads.

use super::frames::FrameId;
use super::function::{At, Builder};
use crate::ir::{Atom, Block, BlockId, LocalId, Rvalue, Stmt, Term, Ty};
use crate::limits::Bound;
use crate::origin::SiteId;
use crate::refusal::Refusal;
use std::collections::{BTreeMap, BTreeSet};
use visual::graph::{Kind, NodeId, Pin, ValueType};
use visual::semantic::Scope;

/// The outputs one evaluation produces together: every output of a call or a
/// collection operation, and otherwise the one asked for.
pub(super) type Group = (FrameId, NodeId, Option<Pin>);

/// The cells of the arrival being built.
#[derive(Default)]
pub(super) struct Shared {
    /// The producers that get cells.
    protected: BTreeSet<Group>,
    /// The producers some path may already have left in a cell.
    cells: BTreeMap<Group, Vec<(Pin, LocalId)>>,
    /// Every cell made, with what it holds.
    made: Vec<(LocalId, Ty)>,
    /// How many sides that may not run enclose what is being worked out.
    pub(super) sides: u32,
}

impl Shared {
    fn charge_resets(&self, statements: &mut crate::limits::Left) -> bool {
        statements.take(self.made.len())
    }
}

/// The values at hand: what each output already worked out holds.
type Memo = BTreeMap<(FrameId, NodeId, Pin), Atom>;

/// A data input that asks for a value.
struct Demand {
    frame: FrameId,
    node: NodeId,
    pin: Pin,
    /// Whether a side that may not run stands between it and the arrival.
    deferred: bool,
    /// Whether it has not been counted yet.
    counted: bool,
}

/// What the walk knows of one producer.
#[derive(Default)]
struct Seen {
    demands: u32,
    deferred: bool,
    walked: bool,
}

/// The group `out` of a node belongs to; `None` when the node only hands on
/// what another one made, which has a cell of its own.
fn group(frame: FrameId, node: NodeId, kind: Kind, out: Pin) -> Option<Group> {
    match kind {
        Kind::Reroute | Kind::Relay(Some(_)) | Kind::Inputs(_) | Kind::Expand(_) => None,
        Kind::Call(_) | Kind::Parent(_) | Kind::Collection(..) | Kind::Row(_) => {
            Some((frame, node, None))
        }
        _ => Some((frame, node, Some(out))),
    }
}

impl Builder<'_, '_> {
    /// Decide which producers of the arrival at `at` need cells.
    pub(super) fn protect(&mut self, at: At) -> Result<(), Refusal> {
        let kind = self.node(at.frame, at.node)?.kind();
        if matches!(kind, Kind::Expand(_) | Kind::Outputs(_)) {
            return Ok(());
        }
        let mut pending = Vec::new();
        self.inputs_of(at.frame, at.node, (false, true), &mut pending)?;
        let mut seen: BTreeMap<Group, Seen> = BTreeMap::new();
        while let Some(demand) = pending.pop() {
            let Some((frame, from, out)) = self.source_of(&demand)? else {
                continue;
            };
            let kind = self.node(frame, from)?.kind();
            if self.bound.contains_key(&(frame, from, out)) || !self.produces(frame, from, kind)? {
                continue;
            }
            let Some(key) = group(frame, from, kind, out) else {
                continue;
            };
            let known = seen.entry(key).or_default();
            known.demands += u32::from(demand.counted);
            let count = demand.counted && !known.walked;
            let spread = demand.deferred && !known.deferred;
            known.deferred |= demand.deferred;
            known.walked |= count;
            if count || spread {
                let context = (known.deferred, count);
                self.inputs_of(frame, from, context, &mut pending)?;
            }
        }
        self.shared.protected = seen
            .into_iter()
            .filter(|(_, known)| known.demands > 1 && known.deferred)
            .map(|(key, _)| key)
            .collect();
        Ok(())
    }

    /// The demands the data inputs of a node make, those of a side marked.
    fn inputs_of(
        &mut self,
        frame: FrameId,
        node: NodeId,
        (deferred, counted): (bool, bool),
        out: &mut Vec<Demand>,
    ) -> Result<(), Refusal> {
        let found = self.node(frame, node)?;
        let view = self.view(frame)?;
        // One wire on both sides of a choice is needed whichever is taken.
        let one = view.source.get(&(node, Pin::True));
        let same = one.is_some() && one == view.source.get(&(node, Pin::False));
        for spec in found.inputs() {
            if !matches!(spec.ty, ValueType::Data(_)) {
                continue;
            }
            let side = match found.kind() {
                Kind::And | Kind::Or => spec.pin == Pin::Right,
                Kind::Select(_) => matches!(spec.pin, Pin::True | Pin::False) && !same,
                _ => false,
            };
            out.push(Demand {
                frame,
                node,
                pin: spec.pin,
                deferred: deferred || side,
                counted,
            });
        }
        Ok(())
    }

    /// The output that feeds a demand, past every node that only hands a
    /// value on; `None` when nothing is wired to it.
    fn source_of(&mut self, demand: &Demand) -> Result<Option<(FrameId, NodeId, Pin)>, Refusal> {
        let (mut frame, mut node, mut pin) = (demand.frame, demand.node, demand.pin);
        loop {
            let paid = self.budget.visits.take(1);
            self.paid(paid, Bound::Visits)?;
            let wired = self.view(frame)?.source.get(&(node, pin)).copied();
            let Some((from, out)) = wired else {
                return Ok(None);
            };
            (node, pin) = match self.node(frame, from)?.kind() {
                Kind::Reroute | Kind::Relay(Some(_)) => (from, Pin::In),
                Kind::Inputs(_) => {
                    let parent = self.frames.get(frame)?.parent;
                    let (outer, user) =
                        parent.ok_or(Refusal::internal("inputs of a body that was not entered"))?;
                    frame = outer;
                    (user, out)
                }
                Kind::Expand(used) => {
                    let (child, outputs) = self.outputs_of(frame, from, used)?;
                    frame = child;
                    (outputs, out)
                }
                _ => return Ok(Some((frame, from, out))),
            };
        }
    }

    /// Whether reading the node works something out: not a node execution
    /// passes, nor a read of a variable of the function.
    fn produces(&mut self, frame: FrameId, node: NodeId, kind: Kind) -> Result<bool, Refusal> {
        if let Kind::Get(variable) = kind {
            let held = self.doc.symbols().variable(variable);
            return Ok(!held.is_some_and(|found| matches!(found.scope, Scope::Local(_))));
        }
        if matches!(kind, Kind::Timeline(_)) {
            return Ok(true);
        }
        let found = self.node(frame, node)?;
        let passed = found
            .inputs()
            .iter()
            .any(|spec| spec.ty == ValueType::Execution);
        Ok(!passed)
    }

    /// Work out the output `out` of `from`, which neither an earlier node nor
    /// this arrival has at hand.
    pub(super) fn produce(
        &mut self,
        frame: FrameId,
        from: NodeId,
        out: Pin,
    ) -> Result<Atom, Refusal> {
        let kind = self.node(frame, from)?.kind();
        let Some(key) = group(frame, from, kind, out) else {
            return self.evaluate(frame, from, out);
        };
        if let Some(slots) = self.shared.cells.get(&key).cloned() {
            return self.look_up(frame, from, out, &slots);
        }
        let atom = self.evaluate(frame, from, out)?;
        if self.shared.sides > 0 && self.shared.protected.contains(&key) {
            self.keep(frame, from, key, (out, atom))?;
        }
        Ok(atom)
    }

    /// What this evaluation gave for `pin`.
    fn produced(
        &self,
        frame: FrameId,
        from: NodeId,
        pin: Pin,
        asked: (Pin, Atom),
    ) -> Result<Atom, Refusal> {
        if pin == asked.0 {
            return Ok(asked.1);
        }
        let held = self.memo.get(&(frame, from, pin)).copied();
        held.ok_or(Refusal::internal("an output that was not produced"))
    }

    /// Leave what a side that may not run has made in new cells.
    fn keep(
        &mut self,
        frame: FrameId,
        from: NodeId,
        key: Group,
        asked: (Pin, Atom),
    ) -> Result<(), Refusal> {
        // A scalar constant is no work and no statement: nothing to keep.
        if !matches!(asked.1, Atom::Local(_)) {
            return Ok(());
        }
        let mut outputs = Vec::new();
        if key.2.is_some() {
            outputs.push((asked.0, asked.1));
        } else {
            for spec in self.node(frame, from)?.outputs() {
                if matches!(spec.ty, ValueType::Data(_)) {
                    let atom = self.produced(frame, from, spec.pin, asked)?;
                    outputs.push((spec.pin, atom));
                }
            }
        }
        let site = self.site(frame, from)?;
        let mut slots = Vec::with_capacity(outputs.len());
        for (pin, atom) in &outputs {
            let held = self.atom_type(*atom)?;
            let slot = self.temp(Ty::Maybe(Box::new(held.clone())))?;
            self.shared.made.push((slot, held));
            slots.push((*pin, slot));
        }
        // The first cell tells whether the group is there: it is filled last.
        for ((_, slot), (_, atom)) in slots.iter().zip(&outputs).rev() {
            self.put(*slot, Rvalue::Wrap(*atom), site)?;
        }
        self.shared.cells.insert(key, slots);
        Ok(())
    }

    pub(super) fn atom_type(&self, atom: Atom) -> Result<Ty, Refusal> {
        Ok(match atom {
            Atom::Int(_) => Ty::Int,
            Atom::Float(_) => Ty::Float,
            Atom::Bool(_) | Atom::Development => Ty::Bool,
            Atom::Local(id) => {
                let index = usize::try_from(id.0).ok();
                let local = index.and_then(|at| self.locals.get(at));
                local
                    .ok_or(Refusal::internal("an unknown local"))?
                    .ty
                    .clone()
            }
        })
    }

    fn put(&mut self, dst: LocalId, value: Rvalue, site: SiteId) -> Result<(), Refusal> {
        self.emit(Stmt::Assign { dst, value, site })
    }

    /// Close the block being built with `term` and go on in `next`.
    pub(super) fn turn(&mut self, term: Term, next: BlockId, site: SiteId) -> Result<(), Refusal> {
        let stmts = std::mem::take(&mut self.cur);
        let block = Block { stmts, term, site };
        self.fill(self.here, block)?;
        self.here = next;
        Ok(())
    }

    /// Take the group from its cells, or work it out when they are empty.
    fn look_up(
        &mut self,
        frame: FrameId,
        from: NodeId,
        out: Pin,
        slots: &[(Pin, LocalId)],
    ) -> Result<Atom, Refusal> {
        let site = self.site(frame, from)?;
        let first = slots
            .first()
            .ok_or(Refusal::internal("a group without cells"))?;
        let mut results = Vec::with_capacity(slots.len());
        for (pin, slot) in slots {
            let Ty::Maybe(held) = self.atom_type(Atom::Local(*slot))? else {
                return Err(Refusal::internal("a cell that is not one"));
            };
            results.push((*pin, *slot, self.temp(*held)?));
        }
        let (hit, miss, join) = (self.reserve()?, self.reserve()?, self.reserve()?);
        let present = self.temp(Ty::Bool)?;
        self.put(present, Rvalue::Present(Atom::Local(first.1)), site)?;
        let branch = Term::Branch {
            condition: Atom::Local(present),
            then: hit,
            otherwise: miss,
        };
        let known = self.copy_memo()?;
        self.turn(branch, hit, site)?;
        for (_, slot, result) in &results {
            self.put(*result, Rvalue::ReadPresent(Atom::Local(*slot)), site)?;
        }
        self.turn(Term::Goto(join), miss, site)?;
        self.shared.sides += 1;
        let asked = self.evaluate(frame, from, out);
        self.shared.sides -= 1;
        let asked = (out, asked?);
        for (pin, _, result) in &results {
            let made = self.produced(frame, from, *pin, asked)?;
            self.put(*result, Rvalue::Use(made), site)?;
        }
        for (_, slot, result) in results.iter().rev() {
            self.put(*slot, Rvalue::Wrap(Atom::Local(*result)), site)?;
        }
        self.turn(Term::Goto(join), join, site)?;
        self.memo = known;
        let mut found = None;
        for (pin, _, result) in results {
            self.memo.insert((frame, from, pin), Atom::Local(result));
            self.show(frame, from, pin, result)?;
            if pin == out {
                found = Some(Atom::Local(result));
            }
        }
        found.ok_or(Refusal::internal("a group without the output asked for"))
    }

    /// A copy of what is at hand, paid for by the entry.
    pub(super) fn copy_memo(&mut self) -> Result<Memo, Refusal> {
        let paid = self.budget.visits.take(self.memo.len());
        self.paid(paid, Bound::Visits)?;
        Ok(self.memo.clone())
    }

    /// Empty every cell of the arrival at the head of its entry block.
    pub(super) fn empty_cells(&mut self, entry: BlockId, site: SiteId) -> Result<(), Refusal> {
        if self.shared.made.is_empty() {
            return Ok(());
        }
        let paid = self.shared.charge_resets(&mut self.budget.statements);
        self.paid(paid, Bound::Visits)?;
        let mut stmts: Vec<Stmt> = std::mem::take(&mut self.shared.made)
            .into_iter()
            .map(|(dst, held)| Stmt::Assign {
                dst,
                value: Rvalue::Empty(held),
                site,
            })
            .collect();
        let slot = usize::try_from(entry.0)
            .ok()
            .and_then(|at| self.blocks.get_mut(at));
        let block = slot
            .and_then(Option::as_mut)
            .ok_or(Refusal::internal("an arrival without its entry"))?;
        stmts.append(&mut block.stmts);
        block.stmts = stmts;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{LocalId, Shared, Ty};
    use crate::limits::Left;

    #[test]
    fn each_cell_reset_costs_one_statement_before_moving_the_cells() {
        let mut cells = Shared::default();
        let mut short = Left(1);
        cells
            .made
            .extend([(LocalId(0), Ty::Int), (LocalId(1), Ty::Bool)]);
        assert!(!cells.charge_resets(&mut short));
        assert_eq!((short.0, cells.made.len()), (1, 2));
        let mut exact = Left(2);
        assert!(cells.charge_resets(&mut exact));
        assert_eq!(exact.0, 0);
    }
}
