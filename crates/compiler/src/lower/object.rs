//! Members of classes: reading, writing, emitting and calling on an object.
//!
//! A node that uses a member works on the object connected to its target, or
//! on the running instance when nothing is connected and the function belongs
//! to that class (ADR decision 6). The receiver is always an explicit atom, so
//! a fault for a null or vanished object is raised at the node that used it.

use super::frames::FrameId;
use super::function::Builder;
use crate::ir::{Atom, Qual, Rvalue, Stmt, Ty};
use crate::origin::SiteId;
use crate::refusal::{Refusal, Unsupported};
use visual::graph::{NodeId, Pin, SymbolId};
use visual::semantic::Scope;

impl Builder<'_, '_> {
    /// The object a member node works on.
    pub(super) fn receiver(
        &mut self,
        frame: FrameId,
        node: NodeId,
        class: SymbolId,
    ) -> Result<Atom, Refusal> {
        if self.view(frame)?.source.contains_key(&(node, Pin::Target)) {
            return self.demand(frame, node, Pin::Target);
        }
        let own = self.declared.owner;
        let runs = own.is_some_and(|owner| self.doc.symbols().inherits(owner, class));
        match self.receiver_local.filter(|_| runs) {
            Some(local) => Ok(Atom::Local(local)),
            None => Err(Refusal::internal("a member used without an object")),
        }
    }

    fn class_of(&self, variable: SymbolId) -> Option<SymbolId> {
        match self.doc.symbols().variable(variable)?.scope {
            Scope::Class(owner) => Some(owner),
            Scope::Member | Scope::Local(_) => None,
        }
    }

    /// The value a `Get` of a variable of a class yields.
    pub(super) fn member_read(
        &mut self,
        variable: SymbolId,
        frame: FrameId,
        from: NodeId,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let class = self
            .class_of(variable)
            .ok_or(Refusal::internal("member without a class"))?;
        let receiver = self.receiver(frame, from, class)?;
        let declared = self.doc.symbols().variable(variable);
        let ty = self
            .doc
            .ty(declared.ok_or(Refusal::internal("unknown member"))?.ty());
        let dst = self.temp(ty)?;
        let class = self.doc.qual(class);
        let value = Rvalue::Member(class, variable, receiver);
        self.emit(Stmt::Assign { dst, value, site })?;
        Ok(Atom::Local(dst))
    }

    pub(super) fn member_write(
        &mut self,
        variable: SymbolId,
        frame: FrameId,
        node: NodeId,
        site: SiteId,
    ) -> Result<(), Refusal> {
        let class = self
            .class_of(variable)
            .ok_or(Refusal::internal("member without a class"))?;
        let receiver = self.receiver(frame, node, class)?;
        let value = self.demand(frame, node, Pin::Value)?;
        let class = self.doc.qual(class);
        self.emit(Stmt::SetMember {
            class,
            field: variable,
            receiver,
            value,
            site,
        })?;
        Ok(())
    }

    pub(super) fn emit_signal(
        &mut self,
        frame: FrameId,
        node: NodeId,
        signal: SymbolId,
        site: SiteId,
    ) -> Result<(), Refusal> {
        let declared = self.doc.symbols().signal(signal);
        let declared = declared.ok_or(Refusal::internal("emit of an unknown signal"))?;
        let Some(owner) = declared.owner else {
            return Err(self.refuse(frame, node, Unsupported::DocumentSignal));
        };
        let receiver = self.receiver(frame, node, owner)?;
        let mut args = Vec::new();
        for port in &declared.parameters {
            if !matches!(
                self.doc.ty(port.ty()),
                Ty::Int | Ty::Float | Ty::Bool | Ty::Text | Ty::Enum(_)
            ) {
                return Err(self.refuse(frame, node, Unsupported::SignalParameter));
            }
            args.push(self.demand(frame, node, Pin::Port(port.id))?);
        }
        let class: Qual = self.doc.qual(owner);
        self.emit(Stmt::Emit {
            class,
            signal,
            receiver,
            args,
            site,
        })?;
        Ok(())
    }
}
