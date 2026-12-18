//! Nodes that move execution: variables, calls, switches and macro bodies.

use super::frames::FrameId;
use super::function::{At, Builder};
use crate::ir::{Atom, Callee, Qual, Rvalue, Stmt, Term};
use crate::origin::SiteId;
use crate::refusal::{Refusal, Unsupported};
use visual::graph::{Kind, Node, NodeId, Pin};
use visual::semantic::Scope;

impl Builder<'_, '_> {
    pub(super) fn set(
        &mut self,
        frame: FrameId,
        id: NodeId,
        variable: visual::graph::SymbolId,
        site: SiteId,
    ) -> Result<Term, Refusal> {
        let declared = self.doc.symbols().variable(variable);
        let scope = declared
            .ok_or(Refusal::internal("set of an unknown variable"))?
            .scope;
        match scope {
            Scope::Local(_) => {
                let value = self.demand(frame, id, Pin::Value)?;
                let dst = self.variable(variable)?;
                self.emit(Stmt::Assign {
                    dst,
                    value: Rvalue::Use(value),
                    site,
                })?;
            }
            Scope::Class(_) => self.member_write(variable, frame, id, site)?,
            Scope::Member => return Err(self.refuse(frame, id, Unsupported::DocumentState)),
        }
        self.goto(frame, id, Pin::Next)
    }

    pub(super) fn call(
        &mut self,
        frame: FrameId,
        id: NodeId,
        callee: visual::graph::SymbolId,
        site: SiteId,
    ) -> Result<Term, Refusal> {
        self.invoke(frame, id, callee, site)?;
        self.goto(frame, id, Pin::Next)
    }

    pub(super) fn switch(
        &mut self,
        frame: FrameId,
        id: NodeId,
        enumeration: visual::graph::SymbolId,
    ) -> Result<Term, Refusal> {
        let value = self.demand(frame, id, Pin::Value)?;
        let declared = self.doc.symbols().enumeration(enumeration);
        let declared = declared.ok_or(Refusal::internal("switch on an unknown enumeration"))?;
        let of = self.doc.qual(enumeration);
        let mut arms = Vec::new();
        for case in &declared.cases {
            let target = self.follow(frame, id, Pin::Port(case.id))?;
            arms.push((of, case.id, target));
        }
        Ok(Term::Switch { value, arms })
    }

    /// Execution enters a use of a body through the tunnel `at.entry`.
    pub(super) fn enter(&mut self, at: At, used: visual::graph::SymbolId) -> Result<Term, Refusal> {
        let item = self.doc.symbols().expansion(used);
        let item = item.ok_or(Refusal::internal("use of an unknown macro"))?;
        let child = self.frame_of(at.frame, at.node, item.graph)?;
        let body = self.doc.graph(item.graph)?;
        let inputs = body
            .nodes()
            .find(|node| node.kind() == Kind::Inputs(used))
            .map(Node::id)
            .ok_or(Refusal::internal("macro body without inputs"))?;
        let tunnel = at
            .entry
            .ok_or(Refusal::internal("use entered without a tunnel"))?;
        self.goto(child, inputs, tunnel)
    }

    /// Execution leaves a body through the tunnel `at.entry` of its outputs.
    pub(super) fn leave(&mut self, at: At) -> Result<Term, Refusal> {
        let frame = self.frames.get(at.frame)?;
        let (parent, user) = frame
            .parent
            .ok_or(Refusal::internal("outputs of a body that was not entered"))?;
        let tunnel = at
            .entry
            .ok_or(Refusal::internal("body left without a tunnel"))?;
        self.goto(parent, user, tunnel)
    }

    /// A call to `callee` made by `node`, with its results bound to locals.
    pub fn invoke(
        &mut self,
        frame: FrameId,
        node: NodeId,
        callee: visual::graph::SymbolId,
        site: SiteId,
    ) -> Result<(), Refusal> {
        let target = self.callee(callee)?;
        let declared = self.node(frame, node)?;
        let mut args = Vec::new();
        let owner = self
            .doc
            .symbols()
            .function(callee)
            .and_then(|held| held.owner);
        if let Some(class) = owner {
            args.push(self.receiver(frame, node, class)?);
        }
        for spec in declared.inputs() {
            if matches!(spec.pin, Pin::Port(_)) {
                args.push(self.demand(frame, node, spec.pin)?);
            }
        }
        // A pure result holds for this arrival only: a later one calls again.
        // What an impure call produced stays until it runs again.
        let pure = self.calls_pure(callee);
        let mut dsts = Vec::new();
        for spec in declared.outputs() {
            if let (Pin::Port(_), visual::graph::ValueType::Data(ty)) = (spec.pin, spec.ty) {
                let local = self.temp(self.doc.ty(ty))?;
                let key = (frame, node, spec.pin);
                if pure {
                    self.memo.insert(key, Atom::Local(local));
                } else {
                    self.bound.insert(key, Atom::Local(local));
                }
                dsts.push(Some(local));
            }
        }
        self.emit(Stmt::Call {
            dsts,
            callee: Callee::Function(target),
            args,
            site,
        })?;
        Ok(())
    }

    pub(super) fn callee(&self, id: visual::graph::SymbolId) -> Result<Qual, Refusal> {
        match self.doc.symbols().taken(id) {
            Some((_, taken)) => Ok(Qual {
                document: taken.origin.document.number(),
                id: taken.origin.symbol,
            }),
            None => Ok(self.doc.qual(id)),
        }
    }
}
