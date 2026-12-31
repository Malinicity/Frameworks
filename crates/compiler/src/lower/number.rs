//! Numeric values: arithmetic, division, conversions and comparisons.
//!
//! An operation whose operands are constants and which always faults is found
//! here, when it is worked out, because only here are its operands known
//! (ADR decision 4, rule 6): it is refused when every arrival at the node that
//! needs it works it out, and a warning when a side that is not certain to run
//! does.

use super::frames::FrameId;
use super::function::Builder;
use crate::ir::{Arithmetic, Atom, Rounding, Rvalue, Ty};
use crate::origin::SiteId;
use crate::refusal::{Reason, Refusal};
use visual::graph::{DataType, NodeId, Pin, Relation};

/// Whether `op` on these constants has no value.
fn integer_faults(op: Arithmetic, left: i64, right: i64) -> bool {
    match op {
        Arithmetic::Add => left.checked_add(right).is_none(),
        Arithmetic::Subtract => left.checked_sub(right).is_none(),
        Arithmetic::Multiply => left.checked_mul(right).is_none(),
        Arithmetic::Divide => right == 0 || left.checked_div(right).is_none(),
        Arithmetic::Remainder => right == 0,
        Arithmetic::Minimum | Arithmetic::Maximum => false,
    }
}

fn float_faults(op: Arithmetic, left: f64, right: f64) -> bool {
    let value = match op {
        Arithmetic::Add => left + right,
        Arithmetic::Subtract => left - right,
        Arithmetic::Multiply => left * right,
        Arithmetic::Divide => left / right,
        Arithmetic::Remainder => left % right,
        Arithmetic::Minimum => left.min(right),
        Arithmetic::Maximum => left.max(right),
    };
    let divides = matches!(op, Arithmetic::Divide | Arithmetic::Remainder);
    (divides && right == 0.0) || !value.is_finite()
}

/// A divisor that is a constant zero makes the division fault whatever it divides.
fn zero_divisor(op: Arithmetic, right: Atom) -> bool {
    let divides = matches!(op, Arithmetic::Divide | Arithmetic::Remainder);
    divides && matches!(right, Atom::Int(0))
        || divides && matches!(right, Atom::Float(held) if held == 0.0)
}

/// `f64` that is already whole, in the range of `i64`.
fn fits(value: f64) -> bool {
    (-9_223_372_036_854_775_808.0_f64..9_223_372_036_854_775_808.0_f64).contains(&value)
}

fn rounded(rounding: Rounding, value: f64) -> f64 {
    match rounding {
        Rounding::Truncate => value.trunc(),
        Rounding::Floor => value.floor(),
        Rounding::Ceiling => value.ceil(),
        Rounding::Nearest => value.round(),
    }
}

impl Builder<'_, '_> {
    /// Say that the operation at `node` always faults: refuse it, or warn when
    /// it is only evaluated on a side that may not run.
    fn always_faults(&mut self, frame: FrameId, node: NodeId) -> Result<(), Refusal> {
        let site = self.site(frame, node)?;
        if self.guarded > 0 {
            self.warnings.push(site);
            return Ok(());
        }
        let origin = self.sites.get(site).cloned();
        match origin {
            Some(origin) => Err(Refusal::at(Reason::AlwaysFaults, origin)),
            None => Err(Refusal::new(Reason::AlwaysFaults)),
        }
    }

    pub(super) fn integer(
        &mut self,
        frame: FrameId,
        from: NodeId,
        op: Arithmetic,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let left = self.demand(frame, from, Pin::Left)?;
        let right = self.demand(frame, from, Pin::Right)?;
        let both =
            matches!((left, right), (Atom::Int(a), Atom::Int(b)) if integer_faults(op, a, b));
        if both || zero_divisor(op, right) {
            self.always_faults(frame, from)?;
        }
        self.assign(Ty::Int, Rvalue::Int(op, left, right), site)
    }

    pub(super) fn real(
        &mut self,
        frame: FrameId,
        from: NodeId,
        op: Arithmetic,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let left = self.demand(frame, from, Pin::Left)?;
        let right = self.demand(frame, from, Pin::Right)?;
        let both =
            matches!((left, right), (Atom::Float(a), Atom::Float(b)) if float_faults(op, a, b));
        if both || zero_divisor(op, right) {
            self.always_faults(frame, from)?;
        }
        self.assign(Ty::Float, Rvalue::Float(op, left, right), site)
    }

    /// A value held between two bounds: not below `Min`, then not above `Max`.
    pub(super) fn clamp(
        &mut self,
        frame: FrameId,
        from: NodeId,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let value = self.demand(frame, from, Pin::Value)?;
        let least = self.demand(frame, from, Pin::Minimum)?;
        let most = self.demand(frame, from, Pin::Maximum)?;
        let raised = Rvalue::Float(Arithmetic::Maximum, value, least);
        let raised = self.assign(Ty::Float, raised, site)?;
        let held = Rvalue::Float(Arithmetic::Minimum, raised, most);
        self.assign(Ty::Float, held, site)
    }

    /// `Divide or`: the quotient, or the fallback for a zero divisor.
    pub(super) fn divide_or(
        &mut self,
        frame: FrameId,
        from: NodeId,
        ty: DataType,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let left = self.demand(frame, from, Pin::Left)?;
        let right = self.demand(frame, from, Pin::Right)?;
        let fallback = self.demand(frame, from, Pin::Fallback)?;
        // Only overflow can fault, and only when the divisor is not zero.
        let overflows = match (left, right) {
            (Atom::Int(a), Atom::Int(b)) => b != 0 && integer_faults(Arithmetic::Divide, a, b),
            (Atom::Float(a), Atom::Float(b)) => b != 0.0 && float_faults(Arithmetic::Divide, a, b),
            _ => false,
        };
        if overflows {
            self.always_faults(frame, from)?;
        }
        let ty = self.doc.ty(ty);
        self.assign(ty, Rvalue::DivideOr(left, right, fallback), site)
    }

    pub(super) fn whole(
        &mut self,
        frame: FrameId,
        from: NodeId,
        rounding: Rounding,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let value = self.demand(frame, from, Pin::Value)?;
        if matches!(value, Atom::Float(held) if !fits(rounded(rounding, held))) {
            self.always_faults(frame, from)?;
        }
        self.assign(Ty::Int, Rvalue::ToInt(rounding, value), site)
    }

    pub(super) fn not(
        &mut self,
        frame: FrameId,
        from: NodeId,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let value = self.demand(frame, from, Pin::Value)?;
        self.assign(Ty::Bool, Rvalue::Not(value), site)
    }

    pub(super) fn compare(
        &mut self,
        frame: FrameId,
        from: NodeId,
        relation: Relation,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let left = self.demand(frame, from, Pin::Left)?;
        let right = self.demand(frame, from, Pin::Right)?;
        self.assign(Ty::Bool, Rvalue::Compare(relation, left, right), site)
    }
}
