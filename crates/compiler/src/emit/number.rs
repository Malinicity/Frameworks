//! Numbers as Rust: checked arithmetic, division, conversions and comparisons.
//!
//! Nothing here is a bare operator that can panic or produce a value the
//! program has no name for. A fault names the node it was raised at (ADR
//! decisions 1 to 3).

use super::imports::{Imports, Need};
use super::stmt::Cx;
use crate::ir::{Arithmetic, Atom, Rounding, Rvalue, Ty};
use crate::live::Set;
use crate::origin::SiteId;
use visual::graph::{Pin, Relation};

/// The Rust that computes `value`, when it is a numeric operation.
pub(super) fn number(
    cx: &Cx<'_>,
    uses: &mut Imports,
    (value, atoms): (&Rvalue, &[Atom]),
    live: &Set,
    site: u32,
) -> Option<String> {
    let read = |at: usize| cx.read(atoms, at, live);
    let pin = match value {
        Rvalue::Int(op, ..) | Rvalue::Float(op, ..) if divides(*op) => Pin::Right,
        _ => Pin::Value,
    };
    let site = cx.blame(SiteId(site), pin);
    Some(match value {
        Rvalue::Int(op, _, _) => integer(uses, (*op, atoms), (&read(0), &read(1)), &site),
        Rvalue::Float(op, _, _) => float(uses, (*op, atoms), (&read(0), &read(1)), &site),
        Rvalue::Within(op, _, _) => {
            let verb = match op {
                Arithmetic::Subtract => ".wrapping_sub(",
                _ => ".wrapping_add(",
            };
            [&read(0), verb, &read(1), ")"].concat()
        }
        Rvalue::DivideOr(_, _, _) => {
            let verb = if is_float(cx, atoms.first()) {
                "divide_or_float"
            } else {
                "divide_or"
            };
            call(uses, verb, &[&read(0), &read(1), &read(2), &site])
        }
        Rvalue::ToFloat(_) => [&read(0), " as f64"].concat(),
        Rvalue::ToInt(rounding, _) => {
            let rounded = match rounding {
                Rounding::Truncate => ".trunc()",
                Rounding::Floor => ".floor()",
                Rounding::Ceiling => ".ceil()",
                Rounding::Nearest => ".round()",
            };
            call(uses, "to_int", &[&[&read(0), rounded].concat(), &site])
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
        Rvalue::Turns(..) => call(uses, "turns", &[&read(0), &read(1), &read(2), &site]),
        Rvalue::Route(count, _) => {
            uses.require(Need::Support);
            let given: Vec<String> = (0..atoms.len()).map(read).collect();
            let count = count.to_string();
            ["support::route(", &count, ", ", &given.join(", "), ")"].concat()
        }
        Rvalue::Routed(_) => {
            uses.require(Need::Support);
            ["support::routed(", &read(0), ")"].concat()
        }
        _ => return None,
    })
}

/// A checked operation of the support module.
fn call(uses: &mut Imports, verb: &str, args: &[&str]) -> String {
    uses.require(Need::Support);
    ["support::", verb, "(", &args.join(", "), ")?"].concat()
}

fn is_float(cx: &Cx<'_>, atom: Option<&Atom>) -> bool {
    match atom {
        Some(Atom::Float(_)) => true,
        Some(Atom::Local(id)) => cx.ty_of(*id) == Some(&Ty::Float),
        _ => false,
    }
}

const fn divides(op: Arithmetic) -> bool {
    matches!(op, Arithmetic::Divide | Arithmetic::Remainder)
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

fn integer(
    uses: &mut Imports,
    (op, atoms): (Arithmetic, &[Atom]),
    (left, right): (&str, &str),
    site: &str,
) -> String {
    if divides(op) && safe_divisor(atoms.get(1)) {
        let sign = if op == Arithmetic::Divide { "/" } else { "%" };
        return ["(", left, " ", sign, " ", right, ")"].concat();
    }
    let verb = match op {
        Arithmetic::Add => "add",
        Arithmetic::Subtract => "subtract",
        Arithmetic::Multiply => "multiply",
        Arithmetic::Divide => "divide",
        Arithmetic::Remainder => "remainder",
        // No node asks for these of integers; the engine's own names serve.
        Arithmetic::Minimum | Arithmetic::Maximum => {
            return [
                "i64::",
                crate::verify::symbol(op),
                "(",
                left,
                ", ",
                right,
                ")",
            ]
            .concat();
        }
    };
    call(uses, verb, &[left, right, site])
}

fn float(
    uses: &mut Imports,
    (op, atoms): (Arithmetic, &[Atom]),
    (left, right): (&str, &str),
    site: &str,
) -> String {
    let symbol = crate::verify::symbol(op);
    // Either of two finite numbers, so nothing to check.
    if matches!(op, Arithmetic::Minimum | Arithmetic::Maximum) {
        return ["f64::", symbol, "(", left, ", ", right, ")"].concat();
    }
    if divides(op) && !safe_divisor(atoms.get(1)) {
        let verb = if op == Arithmetic::Divide {
            "divide_float"
        } else {
            "remainder_float"
        };
        return call(uses, verb, &[left, right, site]);
    }
    call(
        uses,
        "finite",
        &[&[left, " ", symbol, " ", right].concat(), site],
    )
}
