//! What lowering builds, paid for before it is made.

use super::Builder;
use crate::ir::{Local, LocalId, Role, Ty};
use crate::limits::Bound;
use crate::lower::frames::FrameId;
use crate::origin::Origin;
use crate::refusal::{Reason, Refusal};
use visual::document::GraphId;
use visual::graph::NodeId;

impl Builder<'_, '_> {
    /// The refusal of a bound that the node being lowered would pass.
    pub(in crate::lower) fn too_large(&self, of: Bound) -> Refusal {
        let Some((frame, node)) = self.at else {
            let origin = Origin::declaration(self.doc.authoring.id(), self.declared.id);
            return Refusal::at(Reason::TooLarge(of), origin);
        };
        let graph = match self.frames.get(frame) {
            Ok(found) => found.graph,
            Err(refusal) => return refusal,
        };
        let through = match self.frames.through(frame) {
            Ok(chain) => chain,
            Err(refusal) => return refusal,
        };
        let origin = Origin::node(self.doc.authoring.id(), graph, node, &through);
        Refusal::at(Reason::TooLarge(of), origin)
    }

    /// Go on only when what was asked of a budget was there to take.
    pub(in crate::lower) fn paid(&self, paid: bool, of: Bound) -> Result<(), Refusal> {
        if paid {
            Ok(())
        } else {
            Err(self.too_large(of))
        }
    }

    pub fn new_local(&mut self, ty: Ty, role: Role) -> Result<LocalId, Refusal> {
        let paid = self.budget.locals.take(1);
        self.paid(paid, Bound::Locals)?;
        self.locals.push(Local { ty, role });
        Ok(LocalId(crate::origin::number(self.locals.len() - 1)))
    }

    pub fn temp(&mut self, ty: Ty) -> Result<LocalId, Refusal> {
        self.new_local(ty, Role::Temp)
    }

    /// The frame of the body `graph` as used by `node` of `parent`.
    pub(in crate::lower) fn frame_of(
        &mut self,
        parent: FrameId,
        node: NodeId,
        graph: GraphId,
    ) -> Result<FrameId, Refusal> {
        let child = self.frames.child(parent, node, graph);
        let nested = self.frames.through(child)?.len();
        let paid = u32::try_from(nested).is_ok_and(|depth| depth <= self.budget.macros);
        self.paid(paid, Bound::Macros)?;
        Ok(child)
    }
}
