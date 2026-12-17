//! Stable textual names of catalog values. Display labels may change; these do not.

use crate::graph::{DataType, Kind, Pin, SymbolId, Target};

pub(super) const TYPES: [(DataType, &str); 4] = [
    (DataType::Float, "f32"),
    (DataType::Integer, "i64"),
    (DataType::Boolean, "bool"),
    (DataType::Text, "string"),
];

/// Kinds that exist from schema 3 on and carry no reference.
const TYPED_KINDS: [(Kind, &str); 8] = [
    (Kind::Literal(DataType::Float), "literal-f32"),
    (Kind::Literal(DataType::Integer), "literal-i64"),
    (Kind::Literal(DataType::Boolean), "literal-bool"),
    (Kind::Literal(DataType::Text), "literal-string"),
    (Kind::AddInteger, "add-i64"),
    (Kind::SubtractInteger, "subtract-i64"),
    (Kind::MultiplyInteger, "multiply-i64"),
    (Kind::ToFloat, "to-f32"),
];

type Referring = fn(SymbolId) -> Kind;

/// Kinds that refer to a declaration, written as `name=identity`.
const REFERRING: [(Referring, &str); 5] = [
    (Kind::Get, "get="),
    (Kind::Set, "set="),
    (Kind::Call, "call="),
    (Kind::Entry, "entry="),
    (Kind::Return, "return="),
];

/// The kind a schema 3 record names.
pub(super) fn kind(word: &str) -> Option<Kind> {
    if let Some(found) = value(&KINDS, word).or_else(|| value(&TYPED_KINDS, word)) {
        return Some(found);
    }
    REFERRING.iter().find_map(|(make, prefix)| {
        let id = canonical(word.strip_prefix(prefix)?)?;
        Some(make(SymbolId::new(id)))
    })
}

/// Append the name of `kind`. False if it has none.
pub(super) fn write_kind(kind: Kind, out: &mut String) -> bool {
    if let Some(word) = name(&KINDS, kind).or_else(|| name(&TYPED_KINDS, kind)) {
        out.push_str(word);
        return true;
    }
    let Some(id) = kind.symbol() else {
        return false;
    };
    let found = REFERRING.iter().find(|(make, _)| make(id) == kind);
    let Some((_, prefix)) = found else {
        return false;
    };
    out.push_str(prefix);
    out.push_str(&id.number().to_string());
    true
}

pub(super) fn pin(word: &str) -> Option<Pin> {
    if let Some(found) = value(&PINS, word) {
        return Some(found);
    }
    let id = canonical(word.strip_prefix('p')?)?;
    Some(Pin::Port(SymbolId::new(id)))
}

pub(super) fn write_pin(pin: Pin, out: &mut String) -> bool {
    if let Pin::Port(id) = pin {
        out.push('p');
        out.push_str(&id.number().to_string());
        return true;
    }
    let Some(word) = name(&PINS, pin) else {
        return false;
    };
    out.push_str(word);
    true
}

/// An identity in its one written form: decimal digits without a leading zero.
fn canonical(digits: &str) -> Option<u32> {
    let id: u32 = digits.parse().ok()?;
    let leading = digits.len() > 1 && digits.starts_with('0');
    (!leading && !digits.starts_with('+')).then_some(id)
}

pub(super) const KINDS: [(Kind, &str); 16] = [
    (Kind::Damage, "damage"),
    (Kind::Health, "health"),
    (Kind::Subtract, "subtract"),
    (Kind::SetHealth, "set-health"),
    (Kind::Compare, "compare"),
    (Kind::Branch, "branch"),
    (Kind::Death, "death"),
    (Kind::Print, "print"),
    (Kind::Constant, "constant"),
    (Kind::Add, "add"),
    (Kind::Multiply, "multiply"),
    (Kind::Boolean, "boolean"),
    (Kind::Delay, "delay"),
    (Kind::Reroute, "reroute"),
    (Kind::Function, "function"),
    (Kind::Macro, "macro"),
];

pub(super) const PINS: [(Pin, &str); 15] = [
    (Pin::Enter, "enter"),
    (Pin::Next, "next"),
    (Pin::Amount, "amount"),
    (Pin::Value, "value"),
    (Pin::Left, "left"),
    (Pin::Right, "right"),
    (Pin::Result, "result"),
    (Pin::Condition, "condition"),
    (Pin::True, "true"),
    (Pin::False, "false"),
    (Pin::Message, "message"),
    (Pin::Seconds, "seconds"),
    (Pin::Completed, "completed"),
    (Pin::In, "in"),
    (Pin::Out, "out"),
];

pub(super) const TARGETS: [(Target, &str); 3] = [
    (Target::Character, "character"),
    (Target::Entity, "entity"),
    (Target::Global, "global"),
];

pub(super) fn name<T: Copy + PartialEq>(
    table: &[(T, &'static str)],
    value: T,
) -> Option<&'static str> {
    table
        .iter()
        .find(|(candidate, _)| *candidate == value)
        .map(|(_, name)| *name)
}

pub(super) fn value<T: Copy>(table: &[(T, &'static str)], name: &str) -> Option<T> {
    table
        .iter()
        .find(|(_, candidate)| *candidate == name)
        .map(|(value, _)| *value)
}
