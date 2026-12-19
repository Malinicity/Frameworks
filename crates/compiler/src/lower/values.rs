//! Values of the engine: put together, taken apart, worked on and compared.

use super::frames::FrameId;
use super::function::Builder;
use crate::ir::{Atom, Rvalue, Ty};
use crate::origin::SiteId;
use crate::refusal::Refusal;
use visual::graph::{Builtin, Form, NodeId, Operator, Pin};

impl Builder<'_, '_> {
    pub(super) fn compose(
        &mut self,
        (frame, from): (FrameId, NodeId),
        of: Builtin,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let mut parts = Vec::new();
        for (at, _) in (0..).zip(of.components()) {
            parts.push(self.demand(frame, from, Pin::Slot(at))?);
        }
        self.assign(Ty::Builtin(of), Rvalue::Compose(of, parts), site)
    }

    pub(super) fn component(
        &mut self,
        (frame, from): (FrameId, NodeId),
        of: Builtin,
        out: Pin,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let Pin::Slot(at) = out else {
            return Err(Refusal::internal("a part that is not a component"));
        };
        let ty = match of.form() {
            Form::Wholes(_) => Ty::Int,
            _ => Ty::Float,
        };
        let whole = self.demand(frame, from, Pin::Value)?;
        self.assign(ty, Rvalue::Component(of, at, whole), site)
    }

    pub(super) fn operate(
        &mut self,
        (frame, from): (FrameId, NodeId),
        (operator, of): (Operator, Builtin),
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let mut args = vec![self.demand(frame, from, Pin::Left)?];
        if operator.operand(of).is_some() {
            args.push(self.demand(frame, from, Pin::Right)?);
        }
        let ty = Ty::Builtin(operator.result(of));
        self.assign(ty, Rvalue::Operate(operator, of, args), site)
    }

    pub(super) fn same(
        &mut self,
        (frame, from): (FrameId, NodeId),
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let left = self.demand(frame, from, Pin::Left)?;
        let right = self.demand(frame, from, Pin::Right)?;
        self.assign(Ty::Bool, Rvalue::Same(left, right), site)
    }
}
