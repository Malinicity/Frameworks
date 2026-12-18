//! Types and constants as Rust text.

use super::names::Names;
use crate::ir::{Const, Ty};

pub(super) fn ty(names: &Names<'_>, ty: &Ty) -> String {
    match ty {
        Ty::Int => String::from("i64"),
        Ty::Float => String::from("f32"),
        Ty::Bool => String::from("bool"),
        Ty::Text => String::from("String"),
        Ty::Struct(of) => names.structure(*of),
        Ty::Enum(of) => names.enumeration(*of),
        Ty::Object(_) => String::from("Ref"),
        Ty::List(of) => ["Vec<", &self::ty(names, of), ">"].concat(),
        Ty::Set(of) => ["OrderedSet<", &self::ty(names, of), ">"].concat(),
        Ty::Map(by, of) => [
            "OrderedMap<",
            &self::ty(names, by),
            ", ",
            &self::ty(names, of),
            ">",
        ]
        .concat(),
    }
}

pub(super) fn int(value: i64) -> String {
    if value == i64::MIN {
        return String::from("i64::MIN");
    }
    let mut out = String::new();
    if value < 0 {
        out.push_str("(-");
        out.push_str(&value.unsigned_abs().to_string());
        out.push_str("_i64)");
    } else {
        out.push_str(&value.to_string());
        out.push_str("_i64");
    }
    out
}

/// Exact: a value is spelled by its bits unless it is a whole number that
/// every `f32` holds, so no decimal rounding can ever change it.
pub(super) fn float(value: f32) -> String {
    let whole = value.fract() == 0.0 && value.abs() < 16_777_216.0;
    if whole && value.to_bits() != (-0.0_f32).to_bits() {
        let mut out = String::from(if value < 0.0 { "(-" } else { "" });
        out.push_str(&value.abs().to_string());
        out.push_str(".0_f32");
        if value < 0.0 {
            out.push(')');
        }
        return out;
    }
    ["f32::from_bits(", &value.to_bits().to_string(), ")"].concat()
}

pub(super) fn text(value: &str) -> String {
    let mut out = String::from("String::from(\"");
    for character in value.chars() {
        out.extend(character.escape_default());
    }
    out.push_str("\")");
    out
}

pub(super) fn constant(names: &Names<'_>, value: &Const) -> String {
    match value {
        Const::Int(held) => int(*held),
        Const::Float(held) => float(*held),
        Const::Bool(held) => held.to_string(),
        Const::Text(held) => text(held),
        Const::Case(of, case) => [&names.enumeration(*of), "::", &names.case(*of, *case)].concat(),
        Const::Null(_) => String::from("Ref::null()"),
        Const::Record(of, fields) => {
            let mut out = names.structure(*of);
            out.push_str(" { ");
            let declared = names.fields_of(*of);
            for (field, held) in declared.iter().zip(fields) {
                out.push_str(&names.field(*of, *field));
                out.push_str(": ");
                out.push_str(&constant(names, held));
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
            ["OrderedSet::from_items(vec![", &items.join(", "), "])"].concat()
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
            ["OrderedMap::from_entries(vec![", &entries.join(", "), "])"].concat()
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
    use super::bare;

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
