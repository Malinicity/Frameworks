//! Functions that wait.
//!
//! What waits belongs to the instance that runs it and to no caller, so such
//! a function is written where it is called, once for each call, like the body
//! of a macro. Its parameters, locals and results are then locals of the
//! handler, kept across a wait like any other, and calling it allocates
//! nothing. When it ends, what is pending is the call itself.

use super::frames::{FrameId, Frames};
use super::function::{At, Builder};
use super::rest::{Rest, RestId};
use crate::ir::{BlockId, Role, Rvalue, Term};
use crate::limits::Bound;
use crate::origin::SiteId;
use crate::readable::Label;
use crate::refusal::{Refusal, Unsupported};
use visual::graph::{Flow, Kind, Node, Pin, SymbolId, ValueType};

const UNKNOWN: Refusal = Refusal::internal("a waiting function that is gone");

impl Builder<'_, '_> {
    /// Make the locals the function `id` declares, for one run of its body.
    pub(super) fn declare_locals(&mut self, frame: FrameId, id: SymbolId) -> Result<(), Refusal> {
        let symbols = self.doc.symbols();
        for variable in symbols.locals(id) {
            if self.variables.contains_key(&(frame, variable.id)) {
                continue;
            }
            let ty = self.doc.ty(variable.ty());
            let role = Role::Variable(self.doc.qual(variable.id));
            let local = self.new_local(ty, role)?;
            self.variables.insert((frame, variable.id), local);
            let site = self.declaration_site();
            let label = Label::Variable(variable.id);
            self.shown.insert((site, label, local));
            if symbols.is_complete(&variable.default) {
                let value = super::consts::constant(&self.doc, &variable.default)?;
                self.inits.push((frame, local, value));
            }
        }
        Ok(())
    }

    /// In an ability, as in Blueprint, an output of a Sequence that waits does
    /// not hold back the ones after it. When the wait of `at` is inside such
    /// an output, this activation goes on at the returned block, and what is
    /// pending from here on is only what belongs to that output.
    pub(super) fn next_output(&mut self, at: At) -> Result<Option<BlockId>, Refusal> {
        if !self.of_ability() {
            return Ok(None);
        }
        let mut inside = Vec::new();
        let mut next = self.rest;
        while let Some(rest) = self.rests.get(next) {
            let paid = self.budget.visits.take(1);
            self.paid(paid, Bound::Visits)?;
            if !self.outputs_left(rest)? {
                inside.push(rest);
                next = rest.outer;
                continue;
            }
            // A body that returns from inside the branch would lose its caller.
            if rest.frame != Frames::ROOT {
                return Err(self.refuse(at.frame, at.node, Unsupported::TurnInFunction));
            }
            self.rest = next;
            let goes_on = self.apart(|builder| builder.finish());
            let mut own = RestId::default();
            for held in inside.into_iter().rev() {
                own = self.rests.make(Rest { outer: own, ..held });
            }
            self.rest = own;
            return goes_on.map(Some);
        }
        Ok(None)
    }

    /// Whether `rest` is a Sequence with a wired output still to run.
    fn outputs_left(&mut self, rest: Rest) -> Result<bool, Refusal> {
        let kind = self.node(rest.frame, rest.node)?.kind();
        let (Kind::Flow(Flow::Sequence(count)), Pin::Slot(turn)) = (kind, rest.entry) else {
            return Ok(false);
        };
        let wired = &self.view(rest.frame)?.next;
        let mut left = (turn..count).map(Pin::Slot);
        Ok(left.any(|out| wired.contains_key(&(rest.node, out))))
    }

    /// Run the body of `callee` at the call `at`, or go on after the call when
    /// the body ended.
    pub(super) fn run_in_place(
        &mut self,
        at: At,
        callee: SymbolId,
        site: SiteId,
    ) -> Result<Term, Refusal> {
        let (frame, id) = (at.frame, at.node);
        if at.entry == Some(Pin::Next) {
            return self.goto(frame, id, Pin::Next);
        }
        if !self.handler {
            return Err(self.refuse(frame, id, Unsupported::Wait));
        }
        let declared = self.doc.symbols().function(callee).ok_or(UNKNOWN)?;
        let body = self.doc.graph(declared.graph)?;
        let mut nodes = body.nodes();
        let entry = nodes.find(|node| node.kind() == Kind::Entry(callee));
        let entry = entry.ok_or(UNKNOWN)?;
        let child = self.frame_of(frame, id, declared.graph)?;
        self.declare_locals(child, callee)?;
        let mut given = Vec::new();
        for spec in self.node(frame, id)?.inputs() {
            if let Pin::Port(_) = spec.pin {
                given.push((spec.pin, self.demand(frame, id, spec.pin)?));
            }
        }
        for (pin, value) in given {
            let ty = self.atom_type(value)?;
            let dst = self.output((child, entry.id()), pin, ty)?;
            self.store(dst, Rvalue::Use(value), site)?;
        }
        // What is read after a body that ends without saying so is still there.
        self.results(at)?;
        let back = self.rests.make(Rest {
            frame,
            node: id,
            entry: Pin::Next,
            outer: at.rest,
        });
        let begin = self.arrive(At {
            frame: child,
            node: entry.id(),
            entry: None,
            rest: back,
        })?;
        Ok(Term::Goto(begin))
    }

    /// The locals the results of the call `at` are left in.
    fn results(&mut self, at: At) -> Result<Vec<(Pin, crate::ir::LocalId)>, Refusal> {
        let mut found = Vec::new();
        let call: &Node = self.node(at.frame, at.node)?;
        for spec in call.outputs() {
            if let (Pin::Port(_), ValueType::Data(ty)) = (spec.pin, spec.ty) {
                let ty = self.doc.ty(ty);
                found.push((spec.pin, self.output((at.frame, at.node), spec.pin, ty)?));
            }
        }
        Ok(found)
    }

    /// Leave the results where the call hands them out and go on after it,
    /// whatever the body still had pending.
    pub(super) fn hand_back(&mut self, at: At, site: SiteId) -> Result<Term, Refusal> {
        let call = self.frames.get(at.frame)?.parent;
        let (frame, node) = call.ok_or(UNKNOWN)?;
        let (outer, steps) = self.rests.outside(at.rest, frame, node);
        let paid = self.budget.visits.take(steps);
        self.paid(paid, Bound::Visits)?;
        let call = At {
            frame,
            node,
            entry: Some(Pin::Next),
            rest: outer.ok_or(UNKNOWN)?,
        };
        let mut values = Vec::new();
        for (pin, dst) in self.results(call)? {
            values.push((dst, self.demand(at.frame, at.node, pin)?));
        }
        for (dst, value) in values {
            self.store(dst, Rvalue::Use(value), site)?;
        }
        Ok(Term::Goto(self.arrive(call)?))
    }
}
