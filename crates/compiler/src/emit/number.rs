//! Numbers as Rust: checked arithmetic, division, conversions and comparisons.
//!
//! Nothing here is a bare operator that can panic or produce a value the
//! program has no name for. A fault names the node it was raised at (ADR
//! decisions 1 to 3).

use super::stmt::Cx;
use crate::ir::{Arithmetic, Atom, Rounding, Rvalue, Ty};
use crate::live::Set;
use visual::graph::Relation;

/// The Rust that computes `value`, when it is a numeric operation.
pub(super) fn number(
    cx: &Cx<'_>,
    value: &Rvalue,
    atoms: &[Atom],
    live: &Set,
    site: u32,
) -> Option<String> {
    let read = |at: usize| cx.read(atoms, at, live);
    let site = site.to_string();
    Some(match value {
        Rvalue::Int(op, _, _) => integer(*op, atoms, &read(0), &read(1), &site),
        Rvalue::Float(op, _, _) => float(*op, atoms, &read(0), &read(1), &site),
        Rvalue::DivideOr(_, _, _) => {
            let verb = if is_float(cx, atoms.first()) {
                "divide_or_float"
            } else {
                "divide_or"
            };
            call(verb, &[&read(0), &read(1), &read(2), &site])
        }
        Rvalue::ToFloat(_) => [&read(0), " as f32"].concat(),
        Rvalue::ToInt(rounding, _) => {
            let rounded = match rounding {
                Rounding::Truncate => ".trunc()",
                Rounding::Floor => ".floor()",
                Rounding::Ceiling => ".ceil()",
                Rounding::Nearest => ".round()",
            };
            call("to_int", &[&[&read(0), rounded].concat(), &site])
        }
        Rvalue::Not(_) => ["!", &read(0)].concat(),
        Rvalue::Compare(relation, _, _) => {
            let sign = match relation {
                Relation::Equal => "==",
                Relation::NotEqual => "!=",
                Relation::Less => "<",
                Relation::LessOrEqual => "<=",
                Relation::Greater => ">",
                Relation::GreaterOrEqual => ">=",
            };
            ["(", &read(0), " ", sign, " ", &read(1), ")"].concat()
        }
        _ => return None,
    })
}

fn call(verb: &str, args: &[&str]) -> String {
    ["support::", verb, "(", &args.join(", "), ")?"].concat()
}

fn is_float(cx: &Cx<'_>, atom: Option<&Atom>) -> bool {
    match atom {
        Some(Atom::Float(_)) => true,
        Some(Atom::Local(id)) => cx.ty_of(*id) == Some(&Ty::Float),
        _ => false,
    }
}

/// Whether the divisor is a constant that needs no check: not zero and, for
/// integers, not `-1` (`MIN / -1` overflows).
fn safe_divisor(atom: Option<&Atom>) -> bool {
    match atom {
        Some(Atom::Int(held)) => *held != 0 && *held != -1,
        Some(Atom::Float(held)) => *held != 0.0,
        _ => false,
    }
}

fn integer(op: Arithmetic, atoms: &[Atom], left: &str, right: &str, site: &str) -> String {
    let divides = matches!(op, Arithmetic::Divide | Arithmetic::Remainder);
    if divides && safe_divisor(atoms.get(1)) {
        let sign = if op == Arithmetic::Divide { "/" } else { "%" };
        return ["(", left, " ", sign, " ", right, ")"].concat();
    }
    let verb = match op {
        Arithmetic::Add => "add",
        Arithmetic::Subtract => "subtract",
        Arithmetic::Multiply => "multiply",
        Arithmetic::Divide => "divide",
        Arithmetic::Remainder => "remainder",
    };
    call(verb, &[left, right, site])
}

fn float(op: Arithmetic, atoms: &[Atom], left: &str, right: &str, site: &str) -> String {
    let symbol = crate::verify::symbol(op);
    let divides = matches!(op, Arithmetic::Divide | Arithmetic::Remainder);
    if divides && !safe_divisor(atoms.get(1)) {
        let verb = if op == Arithmetic::Divide {
            "divide_float"
        } else {
            "remainder_float"
        };
        return call(verb, &[left, right, site]);
    }
    call("finite", &[&[left, " ", symbol, " ", right].concat(), site])
}
