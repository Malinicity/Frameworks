//! Types and constants as Rust text.

use super::names::Names;
use crate::ir::{Const, Ty};
use visual::semantic::Holding;

/// `ty` as a module other than the one that declares the types writes it.
pub(super) fn ty(names: &Names<'_>, ty: &Ty) -> String {
    spelled(names, ty, false)
}

/// `ty` as the module that declares the structures and enumerations writes it.
pub(super) fn declared(names: &Names<'_>, ty: &Ty) -> String {
    spelled(names, ty, true)
}

fn spelled(names: &Names<'_>, ty: &Ty, local: bool) -> String {
    let held = |ty: &Ty| spelled(names, ty, local);
    match ty {
        Ty::Int => String::from("i64"),
        Ty::Float => String::from("f64"),
        Ty::Bool => String::from("bool"),
        Ty::Text => String::from("String"),
        Ty::Struct(of) if local => names.structure(*of),
        Ty::Enum(of) if local => names.enumeration(*of),
        Ty::Struct(of) => names.structure_path(*of),
        Ty::Enum(of) => names.enumeration_path(*of),
        Ty::Object(_, Holding::Counted) => String::from("crate::support::Held"),
        Ty::Object(..) | Ty::Weak(_) => String::from("crate::support::Ref"),
        Ty::Stored(_) => String::from("crate::support::Stored"),
        Ty::Builtin(of) => super::cross::builtin(*of),
        Ty::List(of) => ["Vec<", &held(of), ">"].concat(),
        Ty::Set(of) => ["crate::collections::OrderedSet<", &held(of), ">"].concat(),
        Ty::Maybe(of) => ["Option<", &held(of), ">"].concat(),
        Ty::Map(by, of) => [
            "crate::collections::OrderedMap<",
            &held(by),
            ", ",
            &held(of),
            ">",
        ]
        .concat(),
    }
}

/// A negative number is spelled as a method call, never with a leading `-`: it
/// then needs no parentheses wherever it lands, as an argument, as what a
/// member is given or as the receiver of another method. rustc reports
/// parentheses that are not needed, and the generated crate denies warnings.
pub(super) fn int(value: i64) -> String {
    if value == i64::MIN {
        return String::from("i64::MIN");
    }
    let mut out = value.unsigned_abs().to_string();
    out.push_str("_i64");
    if value < 0 {
        out.push_str(".wrapping_neg()");
    }
    out
}

/// Exact: a value is spelled by its bits unless it is a whole number that
/// every `f64` holds, so no decimal rounding can ever change it.
pub(super) fn float(value: f64) -> String {
    let whole = value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0;
    if whole && value.to_bits() != (-0.0_f64).to_bits() {
        let mut out = value.abs().to_string();
        out.push_str(".0_f64");
        if value < 0.0 {
            out.push_str(".copysign(-1.0)");
        }
        return out;
    }
    ["f64::from_bits(", &value.to_bits().to_string(), ")"].concat()
}

pub(super) fn text(value: &str) -> String {
    ["String::from(", &quoted(value), ")"].concat()
}

/// `value` as a literal of Rust.
pub(crate) fn quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for character in value.chars() {
        out.extend(character.escape_default());
    }
    out.push('"');
    out
}

pub(super) fn constant(names: &Names<'_>, value: &Const) -> String {
    match value {
        Const::Int(held) => int(*held),
        Const::Float(held) => float(*held),
        Const::Bool(held) => held.to_string(),
        Const::Text(held) => text(held),
        Const::Case(of, case) => {
            [&names.enumeration_path(*of), "::", &names.case(*of, *case)].concat()
        }
        Const::Null(_, Holding::Counted) => String::from("crate::support::Held::null()"),
        Const::Null(..) | Const::Released(_) => String::from("crate::support::Ref::null()"),
        Const::Stored { uid, path, .. } => {
            names.names_file(path);
            [
                "crate::support::Stored { uid: ",
                &text(uid),
                ", path: ",
                &text(path),
                " }",
            ]
            .concat()
        }
        Const::Builtin(of, parts) => super::engine::constant(*of, parts),
        Const::Record(of, fields) => {
            let mut out = names.structure_path(*of);
            out.push_str(" { ");
            let declared = names.fields_of(*of);
            for (field, held) in declared.iter().zip(fields) {
                out.push_str(&names.field(*of, *field));
                out.push_str(": ");
                match names.rows_named(*of, *field) {
                    Some(table) => out.push_str(&super::linked::value(names, held, table)),
                    None => out.push_str(&constant(names, held)),
                }
                out.push_str(", ");
            }
            out.push('}');
            out
        }
        Const::List(_, items) => {
            let items: Vec<String> = items.iter().map(|item| constant(names, item)).collect();
            ["vec![", &items.join(", "), "]"].concat()
        }
        Const::Set(_, items) => {
            let items: Vec<String> = items.iter().map(|item| constant(names, item)).collect();
            [
                "crate::collections::OrderedSet::from_items(vec![",
                &items.join(", "),
                "])",
            ]
            .concat()
        }
        Const::Map(_, _, entries) => {
            let entries: Vec<String> = entries
                .iter()
                .map(|(key, held)| {
                    [
                        "(",
                        &constant(names, key),
                        ", ",
                        &constant(names, held),
                        ")",
                    ]
                    .concat()
                })
                .collect();
            [
                "crate::collections::OrderedMap::from_entries(vec![",
                &entries.join(", "),
                "])",
            ]
            .concat()
        }
    }
}

/// `text` without one pair of parentheses that wraps all of it and holds a
/// single expression, which rustc reports where a value is assigned. A pair
/// that holds a tuple, or two pairs side by side, is left as it is.
pub(super) fn bare(text: &str) -> &str {
    let Some(inner) = text
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
    else {
        return text;
    };
    let mut depth = 0_u32;
    for symbol in inner.chars() {
        match symbol {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => match depth.checked_sub(1) {
                Some(next) => depth = next,
                None => return text,
            },
            ',' if depth == 0 => return text,
            _ => {}
        }
    }
    if depth == 0 { inner } else { text }
}

#[cfg(test)]
mod tests {
    use super::{bare, float, int};

    #[test]
    fn a_number_below_zero_is_spelled_with_nothing_around_it() {
        assert_eq!(int(-520), "520_i64.wrapping_neg()");
        assert_eq!(int(i64::MIN), "i64::MIN");
        assert_eq!(float(-520.0), "520.0_f64.copysign(-1.0)");
        assert_eq!(float(520.0), "520.0_f64");
    }

    #[test]
    fn one_pair_around_one_expression_goes_and_nothing_else_does() {
        assert_eq!(bare("(a != 0_i64)"), "a != 0_i64");
        assert_eq!(bare("(-1_i64)"), "-1_i64");
        assert_eq!(bare("(f(a, b) + 1)"), "f(a, b) + 1");
        // A tuple, two pairs side by side and an unbalanced text stay as they are.
        assert_eq!(bare("(a, b)"), "(a, b)");
        assert_eq!(bare("(a) + (b)"), "(a) + (b)");
        assert_eq!(bare("(a))("), "(a))(");
        assert_eq!(bare("a + b"), "a + b");
        assert_eq!(bare(""), "");
    }
}
