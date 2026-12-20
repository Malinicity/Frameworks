//! Nodes that move execution: variables, calls, switches and macro bodies.

use super::frames::FrameId;
use super::function::{At, Builder};
use crate::ir::{Atom, Callee, Qual, Reach, Rvalue, Stmt, Term};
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
        let Some(declared) = self.doc.symbols().variable(variable) else {
            self.outside_write(variable, frame, id, site)?;
            return self.goto(frame, id, Pin::Next);
        };
        match declared.scope {
            Scope::Local(_) => {
                let value = self.demand(frame, id, Pin::Value)?;
                let dst = self.variable(frame, variable)?;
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
            arms.push((of, self.doc.part(case.id), target));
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
        if self.doc.symbols().native_member(callee).is_some() {
            return self.native_call(frame, node, callee, site);
        }
        let target = self.doc.member(callee);
        let declared = self.node(frame, node)?;
        let mut args = Vec::new();
        let parent = declared.kind() == Kind::Parent(callee);
        let callee_of = match self.doc.symbols().instance_of(Kind::Call(callee)) {
            // What this body replaces, and not what replaces it.
            Some(class) if parent => {
                args.push(Atom::Local(self.itself(class)?));
                Callee::Function(target, self.own.map(|(class, _)| class))
            }
            Some(class) => {
                let (receiver, place) = self.place(frame, node, class, site)?;
                args.push(receiver);
                self.reach(place, target)
            }
            None => Callee::Function(target, None),
        };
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
                let ty = self.doc.ty(ty);
                let local = if pure {
                    let local = self.temp(ty)?;
                    let key = (frame, node, spec.pin);
                    self.memo.insert(key, Atom::Local(local));
                    self.show(frame, node, spec.pin, local)?;
                    local
                } else {
                    self.output((frame, node), spec.pin, ty)?
                };
                dsts.push(Some(local));
            }
        }
        self.emit(Stmt::Call {
            dsts,
            callee: callee_of,
            args,
            site,
        })?;
        Ok(())
    }

    /// What a call of `method` enters on an object of the class `place`, or
    /// of one only known when it runs.
    fn reach(&mut self, place: Option<Qual>, method: Qual) -> Callee {
        match place {
            Some(class) => Callee::Function(self.family.runs(class, method), Some(class)),
            None => self.any(method, Reach::Call),
        }
    }
}
