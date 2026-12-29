//! Values that are worked out only when the arm that needs them is taken.
//!
//! `And`, `Or` and `Select` evaluate the operands that decide the result and
//! no other (ADR decision 4, rule 4). The block being built is closed with a
//! branch, each arm works out its own operand in a block of its own, and both
//! arms leave their value in one local before they meet again.

use super::frames::FrameId;
use super::function::Builder;
use crate::ir::{Atom, Block, Rvalue, Stmt, Term, Ty};
use crate::limits::Bound;
use crate::origin::SiteId;
use crate::refusal::Refusal;
use visual::graph::{Kind, NodeId, Pin};

/// What one side of a choice gives.
#[derive(Clone, Copy)]
pub(super) enum Arm {
    /// The value of an input pin, worked out only when this side is taken.
    Input(Pin),
    /// A value that is already known.
    Known(Atom),
}

impl Builder<'_, '_> {
    /// The value of a lazy node: `And`, `Or` or `Select`.
    pub(super) fn lazy(
        &mut self,
        frame: FrameId,
        from: NodeId,
        kind: Kind,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        match kind {
            Kind::And => {
                let left = self.demand(frame, from, Pin::Left)?;
                let (then, otherwise) = (Arm::Input(Pin::Right), Arm::Known(Atom::Bool(false)));
                self.choose(frame, from, Ty::Bool, left, (then, otherwise), site)
            }
            Kind::Or => {
                let left = self.demand(frame, from, Pin::Left)?;
                let (then, otherwise) = (Arm::Known(Atom::Bool(true)), Arm::Input(Pin::Right));
                self.choose(frame, from, Ty::Bool, left, (then, otherwise), site)
            }
            Kind::Select(held) => {
                let condition = self.demand(frame, from, Pin::Condition)?;
                let arms = (Arm::Input(Pin::True), Arm::Input(Pin::False));
                let ty = self.doc.ty(held);
                self.choose(frame, from, ty, condition, arms, site)
            }
            _ => Err(Refusal::internal("a lazy value of a node that is not lazy")),
        }
    }

    /// `then` when `condition` holds, `otherwise` when it does not.
    ///
    /// A condition that is a constant needs no branch: the arm that is not
    /// chosen is never worked out and cannot fault. Otherwise nothing worked
    /// out inside an arm is at hand after the arms meet; what an arm made is
    /// kept in a cell, so that a later demand does not work it out again.
    fn choose(
        &mut self,
        frame: FrameId,
        from: NodeId,
        ty: Ty,
        condition: Atom,
        arms: (Arm, Arm),
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let (then, otherwise) = arms;
        if let Atom::Bool(decided) = condition {
            let chosen = if decided { then } else { otherwise };
            return self.arm(frame, from, chosen);
        }
        if let (Arm::Input(first), Arm::Input(second)) = (then, otherwise) {
            // One wire on both sides is needed whichever is taken. Two
            // inputs without a wire may hold different values.
            let view = self.view(frame)?;
            let first = view.source.get(&(from, first)).copied();
            let second = view.source.get(&(from, second)).copied();
            if let (Some(one), Some(other)) = (first, second)
                && one == other
            {
                return self.value(frame, one.0, one.1);
            }
        }
        let result = self.temp(ty)?;
        let (first, second, join) = (self.reserve()?, self.reserve()?, self.reserve()?);
        let head = self.here;
        let stmts = std::mem::take(&mut self.cur);
        let term = Term::Branch {
            condition,
            then: first,
            otherwise: second,
        };
        self.fill(head, Block { stmts, term, site })?;
        let known = self.copy_memo()?;
        // Whatever a side that is not certain to run would fault on is only a
        // warning there (ADR decision 4, rule 6).
        self.guarded += 1;
        self.shared.sides += 1;
        for (block, side) in [(first, then), (second, otherwise)] {
            self.here = block;
            let paid = self.budget.visits.take(known.len());
            self.paid(paid, Bound::Visits)?;
            self.memo = known.clone();
            let value = self.arm(frame, from, side)?;
            self.emit(Stmt::Assign {
                dst: result,
                value: Rvalue::Use(value),
                site,
            })?;
            let stmts = std::mem::take(&mut self.cur);
            let tail = self.here;
            self.fill(
                tail,
                Block {
                    stmts,
                    term: Term::Goto(join),
                    site,
                },
            )?;
        }
        self.guarded -= 1;
        self.shared.sides -= 1;
        self.memo = known;
        self.here = join;
        Ok(Atom::Local(result))
    }

    fn arm(&mut self, frame: FrameId, from: NodeId, side: Arm) -> Result<Atom, Refusal> {
        match side {
            Arm::Input(pin) => self.demand(frame, from, pin),
            Arm::Known(value) => Ok(value),
        }
    }
}
