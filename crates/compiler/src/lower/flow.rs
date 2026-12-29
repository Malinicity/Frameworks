//! Nodes that decide which way execution goes and how many times.
//!
//! None of them adds anything to the program form but blocks: a sequence is
//! its paths one after the other, a loop is a block that its body jumps back
//! to. What a node remembers between arrivals is a field of the instance (see
//! `state`).

use super::frames::FrameId;
use super::function::{At, Builder};
use super::rest::Rest;
use crate::ir::{Arithmetic, Atom, BlockId, Const, LocalId, Rvalue, Stmt, Term, Ty};
use crate::limits::Bound;
use crate::origin::SiteId;
use crate::refusal::{Refusal, Unsupported};
use visual::graph::{DataType, Flow, NodeId, Operation, Pin, Relation};

/// What a loop keeps from one turn to the next.
const LEFT: u8 = 0;
const STEP: u8 = 1;
const ITEMS: u8 = 2;
const VALUES: u8 = 3;

impl Builder<'_, '_> {
    /// How execution arrives at a flow node by `pin`, and what is pending
    /// there. Only what is inside a loop may leave or continue it, and
    /// nothing inside may begin it again: that would leave a turn pending for
    /// each time it does.
    pub(super) fn approach(
        &mut self,
        frame: FrameId,
        node: NodeId,
        returns: bool,
        pin: Pin,
    ) -> Result<At, Refusal> {
        let mut at = At {
            frame,
            node,
            entry: Some(pin),
            rest: self.rest,
        };
        if !returns {
            return Ok(at);
        }
        let (outer, steps) = self.rests.outside(self.rest, frame, node);
        let paid = self.budget.visits.take(steps);
        self.paid(paid, Bound::Visits)?;
        match (pin, outer) {
            (Pin::Enter, None) => {}
            (Pin::Enter, Some(_)) => {
                return Err(self.refuse(frame, node, Unsupported::Reentry));
            }
            (_, Some(outer)) => at.rest = outer,
            (_, None) => return Err(self.refuse(frame, node, Unsupported::OutsideLoop)),
        }
        Ok(at)
    }

    /// The block a path that ends here goes on in.
    pub(super) fn finish(&mut self) -> Result<BlockId, Refusal> {
        match self.rests.get(self.rest) {
            None => self.end_block(),
            Some(rest) => self.arrive(At {
                frame: rest.frame,
                node: rest.node,
                entry: Some(rest.entry),
                rest: rest.outer,
            }),
        }
    }

    /// Go out by `out`, to come back by `back` when that ends.
    pub(super) fn held(&mut self, at: At, out: Pin, back: Pin) -> Result<BlockId, Refusal> {
        let rest = self.rests.make(Rest {
            frame: at.frame,
            node: at.node,
            entry: back,
            outer: at.rest,
        });
        let outer = std::mem::replace(&mut self.rest, rest);
        let target = self.follow(at.frame, at.node, out);
        self.rest = outer;
        target
    }

    pub(super) fn flow(&mut self, at: At, flow: Flow, site: SiteId) -> Result<Term, Refusal> {
        let (frame, id) = (at.frame, at.node);
        let entry = at
            .entry
            .ok_or(Refusal::internal("a flow node entered without a pin"))?;
        if entry == Pin::Break {
            return self.goto(frame, id, Pin::Completed);
        }
        match flow {
            Flow::Sequence(_) => {
                let turn = match entry {
                    Pin::Slot(turn) => turn,
                    _ => 0,
                };
                let out = Pin::Slot(turn);
                if !flow.holds(out) {
                    return self.goto(frame, id, out);
                }
                let back = Pin::Slot(turn.saturating_add(1));
                let told = self.faults.len();
                let target = self.held(at, out, back)?;
                // A path that broke off may never come back, so the turns
                // after it are lowered from here.
                if self.faults.len() > told {
                    let entry = Some(back);
                    self.apart(|builder| builder.arrive(At { entry, ..at }))?;
                }
                Ok(Term::Goto(target))
            }
            Flow::While => {
                let condition = self.demand(frame, id, Pin::Condition)?;
                self.turn_while(at, condition)
            }
            Flow::For => self.range(at, entry, site),
            Flow::Each(ty) => self.each(at, entry, ty, site),
            Flow::Match(ty, count) => self.matched(at, (ty, count), site),
            Flow::Assert => self.assert(at, site),
            Flow::Fail => {
                let message = self.demand(frame, id, Pin::Message)?;
                Ok(Term::Fail { message, site })
            }
            Flow::Gate(_) | Flow::Once(_) | Flow::Times | Flow::Flip | Flow::Multi(_) => {
                self.remembering(at, flow, entry, site)
            }
            Flow::Retrigger => {
                let seconds = self.demand(frame, id, Pin::Seconds)?;
                self.wait(at, crate::ir::Awaited::Restart(seconds), site)
            }
        }
    }

    /// Another turn when `more` holds, and what follows the loop when not.
    fn turn_while(&mut self, at: At, more: Atom) -> Result<Term, Refusal> {
        if more == Atom::Bool(false) {
            return self.goto(at.frame, at.node, Pin::Completed);
        }
        let then = self.held(at, Pin::Body, Pin::Continue)?;
        if more == Atom::Bool(true) {
            return Ok(Term::Goto(then));
        }
        let otherwise = self.follow(at.frame, at.node, Pin::Completed)?;
        Ok(Term::Branch {
            condition: more,
            then,
            otherwise,
        })
    }

    /// Close the block being built: go on in a new one when `condition`
    /// holds, and to `otherwise` when not.
    pub(super) fn only_if(
        &mut self,
        condition: Atom,
        otherwise: BlockId,
        site: SiteId,
    ) -> Result<(), Refusal> {
        let then = self.reserve()?;
        let term = Term::Branch {
            condition,
            then,
            otherwise,
        };
        self.turn(term, then, site)
    }

    /// The local a node leaves the output `pin` in. A node that is lowered
    /// again, with something else pending, uses the same one: what reads it
    /// may have been lowered before.
    pub(super) fn output(
        &mut self,
        (frame, node): (FrameId, NodeId),
        pin: Pin,
        ty: Ty,
    ) -> Result<LocalId, Refusal> {
        let key = (frame, node, pin);
        if let Some(Atom::Local(held)) = self.bound.get(&key) {
            return Ok(*held);
        }
        let local = self.temp(ty)?;
        self.bound.insert(key, Atom::Local(local));
        self.show(frame, node, pin, local)?;
        Ok(local)
    }

    /// The same for what a loop keeps for itself.
    pub(super) fn own(&mut self, at: At, what: u8, ty: Ty) -> Result<LocalId, Refusal> {
        let key = (at.frame, at.node, what);
        if let Some(Atom::Local(held)) = self.turns.get(&key) {
            return Ok(*held);
        }
        let local = self.temp(ty)?;
        self.turns.insert(key, Atom::Local(local));
        Ok(local)
    }

    fn owned(&self, at: At, what: u8) -> Result<Atom, Refusal> {
        let held = self.turns.get(&(at.frame, at.node, what)).copied();
        held.ok_or(Refusal::internal("a turn of a loop that did not begin"))
    }

    pub(super) fn store(
        &mut self,
        dst: LocalId,
        value: Rvalue,
        site: SiteId,
    ) -> Result<(), Refusal> {
        self.emit(Stmt::Assign { dst, value, site })
    }

    /// Keep `value` for the turns that follow. A constant needs no place.
    fn keep_for_turns(
        &mut self,
        at: At,
        what: u8,
        value: Atom,
        site: SiteId,
    ) -> Result<(), Refusal> {
        if !matches!(value, Atom::Local(_)) {
            self.turns.insert((at.frame, at.node, what), value);
            return Ok(());
        }
        let ty = self.atom_type(value)?;
        let dst = self.own(at, what, ty)?;
        self.store(dst, Rvalue::Use(value), site)
    }

    /// How many turns are left is what decides whether there is another, so
    /// the index never goes past the last one and cannot overflow.
    fn range(&mut self, at: At, entry: Pin, site: SiteId) -> Result<Term, Refusal> {
        let (frame, id) = (at.frame, at.node);
        let left = self.own(at, LEFT, Ty::Int)?;
        let index = self.output((frame, id), Pin::Index, Ty::Int)?;
        let more = Rvalue::Compare(Relation::Greater, Atom::Local(left), Atom::Int(0));
        if entry == Pin::Enter {
            let first = self.demand(frame, id, Pin::First)?;
            let last = self.demand(frame, id, Pin::Last)?;
            let step = self.demand(frame, id, Pin::Step)?;
            self.store(left, Rvalue::Turns(first, last, step), site)?;
            self.store(index, Rvalue::Use(first), site)?;
            self.keep_for_turns(at, STEP, step, site)?;
            let more = self.assign(Ty::Bool, more, site)?;
            return self.turn_while(at, more);
        }
        // There was a turn left to come from, and another is ahead of the index.
        let fewer = Rvalue::Within(Arithmetic::Subtract, Atom::Local(left), Atom::Int(1));
        self.store(left, fewer, site)?;
        let more = self.assign(Ty::Bool, more, site)?;
        let done = self.follow(frame, id, Pin::Completed)?;
        self.only_if(more, done, site)?;
        let step = self.owned(at, STEP)?;
        let next = Rvalue::Within(Arithmetic::Add, Atom::Local(index), step);
        self.store(index, next, site)?;
        Ok(Term::Goto(self.held(at, Pin::Body, Pin::Continue)?))
    }

    /// One turn for each item of the collection as it was on arrival.
    fn each(&mut self, at: At, entry: Pin, ty: DataType, site: SiteId) -> Result<Term, Refusal> {
        let (frame, id) = (at.frame, at.node);
        let list = |of: DataType| Ty::List(Box::new(self.doc.ty(of)));
        let (first, second) = match ty {
            DataType::List(of) => (list(of.ty()), None),
            DataType::Set(by) => (list(by.ty()), None),
            DataType::Map(by, of) => (list(by.ty()), Some(list(of.ty()))),
            _ => return Err(Refusal::internal("a loop over what holds no items")),
        };
        let (out, whole) = if second.is_some() {
            (Pin::Key, self.doc.ty(ty))
        } else {
            (Pin::Item, self.doc.ty(ty))
        };
        // Where the turn is. An index is an output only where it means one.
        let place = if second.is_some() {
            self.own(at, LEFT, Ty::Int)?
        } else {
            self.output((frame, id), Pin::Index, Ty::Int)?
        };
        let items = self.own(at, ITEMS, first.clone())?;
        if entry == Pin::Enter {
            let given = self.demand(frame, id, Pin::In)?;
            match ty {
                DataType::List(_) => self.store(items, Rvalue::Use(given), site)?,
                DataType::Set(_) => {
                    self.listed(items, Operation::Items, &whole, given, site)?;
                }
                _ => self.listed(items, Operation::Keys, &whole, given, site)?,
            }
            if let Some(held) = &second {
                let values = self.own(at, VALUES, held.clone())?;
                self.listed(values, Operation::Values, &whole, given, site)?;
            }
            self.store(place, Rvalue::Const(Const::Int(0)), site)?;
        } else {
            // The place was below the length of a list.
            let next = Rvalue::Within(Arithmetic::Add, Atom::Local(place), Atom::Int(1));
            self.store(place, next, site)?;
        }
        let length = self.temp(Ty::Int)?;
        self.emit(Stmt::Collect {
            dsts: [Some(length), None],
            op: Operation::Length,
            ty: first.clone(),
            args: Vec::from([Atom::Local(items)]),
            missing: None,
            site,
        })?;
        let more = Rvalue::Compare(Relation::Less, Atom::Local(place), Atom::Local(length));
        let more = self.assign(Ty::Bool, more, site)?;
        let done = self.follow(frame, id, Pin::Completed)?;
        self.only_if(more, done, site)?;
        self.item(at, (items, &first), (out, place), site)?;
        if let Some(held) = second {
            let values = self.own(at, VALUES, held.clone())?;
            self.item(at, (values, &held), (Pin::Value, place), site)?;
        }
        Ok(Term::Goto(self.held(at, Pin::Body, Pin::Continue)?))
    }

    fn listed(
        &mut self,
        dst: LocalId,
        op: Operation,
        ty: &Ty,
        given: Atom,
        site: SiteId,
    ) -> Result<(), Refusal> {
        self.emit(Stmt::Collect {
            dsts: [Some(dst), None],
            op,
            ty: ty.clone(),
            args: Vec::from([given]),
            missing: None,
            site,
        })
    }

    /// Leave the item of `list` at `place` in the output `out`.
    fn item(
        &mut self,
        at: At,
        (list, ty): (LocalId, &Ty),
        (out, place): (Pin, LocalId),
        site: SiteId,
    ) -> Result<(), Refusal> {
        let Ty::List(held) = ty else {
            return Err(Refusal::internal("items that are not a list"));
        };
        let dst = self.output((at.frame, at.node), out, (**held).clone())?;
        self.store(
            dst,
            Rvalue::Item(Atom::Local(list), Atom::Local(place)),
            site,
        )
    }

    /// The first case equal to the value; a later one is not worked out.
    fn matched(
        &mut self,
        at: At,
        (ty, count): (DataType, u8),
        site: SiteId,
    ) -> Result<Term, Refusal> {
        let (frame, id) = (at.frame, at.node);
        let value = self.demand(frame, id, Pin::Value)?;
        for case in (0..count).map(Pin::Slot) {
            // What a later case would fault on may never be asked.
            let later = u32::from(case != Pin::Slot(0));
            self.guarded += later;
            let held = self.demand(frame, id, case);
            self.guarded -= later;
            let held = held?;
            let same = if ty == DataType::Integer {
                Rvalue::Compare(Relation::Equal, value, held)
            } else {
                Rvalue::Same(value, held)
            };
            let same = self.assign(Ty::Bool, same, site)?;
            let target = self.follow(frame, id, case)?;
            let next = self.reserve()?;
            let term = Term::Branch {
                condition: same,
                then: target,
                otherwise: next,
            };
            self.turn(term, next, site)?;
        }
        self.goto(frame, id, Pin::Fallback)
    }

    fn assert(&mut self, at: At, site: SiteId) -> Result<Term, Refusal> {
        let (frame, id) = (at.frame, at.node);
        let condition = self.demand(frame, id, Pin::Condition)?;
        let next = self.follow(frame, id, Pin::Next)?;
        if condition == Atom::Bool(true) {
            return Ok(Term::Goto(next));
        }
        let failed = self.reserve()?;
        let term = Term::Branch {
            condition,
            then: next,
            otherwise: failed,
        };
        self.turn(term, failed, site)?;
        self.guarded += 1;
        let message = self.demand(frame, id, Pin::Message);
        self.guarded -= 1;
        Ok(Term::Fail {
            message: message?,
            site,
        })
    }
}
