//! The nodes that work on a reference to an object and not on a member of it.

use super::frames::FrameId;
use super::function::Builder;
use crate::ir::{Atom, Const, Rvalue, Stmt, Term, Ty};
use crate::origin::SiteId;
use crate::refusal::Refusal;
use visual::graph::{NodeId, Pin, Refer, SymbolId};

impl Builder<'_, '_> {
    pub(super) fn refer(
        &mut self,
        at: (FrameId, NodeId),
        refer: Refer,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        match refer {
            Refer::Itself(class) => {
                let wanted = self.doc.object(class);
                let itself = Atom::Local(self.itself(class)?);
                self.fit(itself, &wanted, site)
            }
            Refer::Valid(class) => {
                let held = self.demand(at.0, at.1, Pin::Value)?;
                self.known(held, class, site)
            }
            Refer::Is(_, class) => {
                let held = self.demand(at.0, at.1, Pin::Value)?;
                self.known(held, class, site)
            }
            Refer::Cast(..) => Err(Refusal::internal("a cast read before it ran")),
        }
    }

    /// Whether `held` names an object that exists and is of `class`.
    fn known(&mut self, held: Atom, class: SymbolId, site: SiteId) -> Result<Atom, Refusal> {
        let Ty::Object(wanted, _) = self.doc.object(class) else {
            return Err(Refusal::internal("a class that has no objects"));
        };
        self.assign(Ty::Bool, Rvalue::Is(wanted, held), site)
    }

    /// Go on with the object as `class`, or by the other way without it.
    pub(super) fn cast(
        &mut self,
        at: (FrameId, NodeId),
        (_, class): (SymbolId, SymbolId),
        site: SiteId,
    ) -> Result<Term, Refusal> {
        let held = self.demand(at.0, at.1, Pin::Value)?;
        let wanted = self.doc.object(class);
        let dst = self.output(at, Pin::Result, wanted.clone())?;
        let condition = self.known(held, class, site)?;
        let missed = self.reserve()?;
        self.only_if(condition, missed, site)?;
        let found = self.fit(held, &wanted, site)?;
        self.emit(Stmt::Assign {
            dst,
            value: Rvalue::Use(found),
            site,
        })?;
        let next = self.goto(at.0, at.1, Pin::Next)?;
        self.turn(next, missed, site)?;
        let Ty::Object(of, holding) = wanted else {
            return Err(Refusal::internal("a cast to something that is not a class"));
        };
        self.emit(Stmt::Assign {
            dst,
            value: Rvalue::Const(Const::Null(of, holding)),
            site,
        })?;
        self.goto(at.0, at.1, Pin::False)
    }
}
