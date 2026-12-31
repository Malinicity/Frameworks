//! Stable textual names of catalog values. Display labels may change; these do not.

mod content;
mod flow;
mod gather;
mod listen;
mod refer;
mod service;

pub(super) use content::{CLOCKS, TRACKS};

use super::Dialect;
use super::values::{read_type, write_type};
use crate::graph::{Builtin, DataType, Kind, Operator, Pin, Relation, SymbolId, Target};

pub(super) const TYPES: [(DataType, &str); 4] = [
    (DataType::Float, "f64"),
    (DataType::Integer, "i64"),
    (DataType::Boolean, "bool"),
    (DataType::Text, "string"),
];

/// Kinds that exist from schema 3 on and carry no reference.
const TYPED_KINDS: [(Kind, &str); 25] = [
    (Kind::Literal(DataType::Float), "literal-f64"),
    (Kind::Literal(DataType::Integer), "literal-i64"),
    (Kind::Literal(DataType::Boolean), "literal-bool"),
    (Kind::Literal(DataType::Text), "literal-string"),
    (Kind::AddInteger, "add-i64"),
    (Kind::SubtractInteger, "subtract-i64"),
    (Kind::MultiplyInteger, "multiply-i64"),
    (Kind::ToFloat, "to-f64"),
    (Kind::DivideInteger, "divide-i64"),
    (Kind::RemainderInteger, "remainder-i64"),
    (Kind::Divide, "divide-f64"),
    (Kind::Remainder, "remainder-f64"),
    (Kind::Minimum, "min-f64"),
    (Kind::Maximum, "max-f64"),
    (Kind::Clamp, "clamp-f64"),
    (Kind::DivideOrInteger, "divide-or-i64"),
    (Kind::DivideOr, "divide-or-f64"),
    (Kind::Truncate, "truncate-f64"),
    (Kind::Floor, "floor-f64"),
    (Kind::Ceiling, "ceiling-f64"),
    (Kind::Round, "round-f64"),
    (Kind::Not, "not"),
    (Kind::And, "and"),
    (Kind::Or, "or"),
    (Kind::CancelWaits, "cancel-waits"),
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

/// Kinds that refer to a declaration and exist from schema 4 on.
const EXTENDED: [(Referring, &str); 13] = [
    (Kind::Parent, "parent="),
    (Kind::Make, "make="),
    (Kind::Break, "break="),
    (Kind::Field, "field="),
    (Kind::With, "with="),
    (Kind::Switch, "switch="),
    (Kind::Equal, "equal="),
    (Kind::Emit, "emit="),
    (Kind::Handler, "handler="),
    (Kind::Await, "await="),
    (Kind::Expand, "expand="),
    (Kind::Inputs, "inputs="),
    (Kind::Outputs, "outputs="),
];

const MERGE: &str = "merge";
const RELAY: &str = "reroute-";
const EXECUTION: &str = "exec";
const LITERAL: &str = "literal:";

const COMPOSE: &str = "compose:";
const DECOMPOSE: &str = "decompose:";
const OPERATE: &str = "operate:";
const SAME: &str = "same:";
const SELECT: &str = "select:";
const RELATE: &str = "relate:";

/// Kinds over a value type, which exist from the current schema on.
fn valued(word: &str, dialect: Dialect) -> Option<Kind> {
    if let Some(of) = word.strip_prefix(COMPOSE) {
        return Some(Kind::Compose(made(of)?));
    }
    if let Some(of) = word.strip_prefix(DECOMPOSE) {
        return Some(Kind::Decompose(made(of)?));
    }
    if let Some(rest) = word.strip_prefix(OPERATE) {
        let (operator, of) = rest.split_once(':')?;
        let mut operators = Operator::ALL.into_iter();
        let operator = operators.find(|held| held.word() == operator)?;
        let of = Builtin::of_word(of).filter(|of| operator.admits(*of))?;
        return Some(Kind::Operate(operator, of));
    }
    if let Some(ty) = word.strip_prefix(SAME) {
        let ty = read_type(ty, dialect)?;
        return (!is_number(ty)).then_some(Kind::Same(ty));
    }
    if let Some(ty) = word.strip_prefix(SELECT) {
        return Some(Kind::Select(read_type(ty, dialect)?));
    }
    let found = refer::read(word).or_else(|| listen::read(word));
    let found = found.or_else(|| service::read(word));
    let found = found.or_else(|| gather::read(word, dialect));
    let found = found.or_else(|| referring(&content::KINDS, word));
    found.or_else(|| flow::read(word, dialect))
}

const fn is_number(ty: DataType) -> bool {
    matches!(ty, DataType::Integer | DataType::Float)
}

/// A type of the engine that is made of numbers.
fn made(word: &str) -> Option<Builtin> {
    Builtin::of_word(word).filter(|of| !of.components().is_empty())
}

/// Kinds that carry a primitive type: a selection of one type, or a
/// comparison of two numbers.
fn parametric(word: &str, dialect: Dialect) -> Option<Kind> {
    if let Some(ty) = word.strip_prefix(SELECT) {
        let ty = read_type(ty, dialect).filter(|ty| ty.is_primitive())?;
        return Some(Kind::Select(ty));
    }
    let (relation, ty) = word.strip_prefix(RELATE)?.split_once(':')?;
    let ty = read_type(ty, dialect)?;
    let relation = Relation::ALL
        .into_iter()
        .find(|candidate| candidate.word() == relation)?;
    is_number(ty).then_some(Kind::Relate(relation, ty))
}

fn write_parametric(kind: Kind, out: &mut String) -> bool {
    match kind {
        Kind::Select(ty) => {
            out.push_str(SELECT);
            write_type(ty, out);
        }
        Kind::Relate(relation, ty) => {
            out.push_str(RELATE);
            out.push_str(relation.word());
            out.push(':');
            write_type(ty, out);
        }
        Kind::Compose(of) => {
            out.push_str(COMPOSE);
            out.push_str(of.word());
        }
        Kind::Decompose(of) => {
            out.push_str(DECOMPOSE);
            out.push_str(of.word());
        }
        Kind::Operate(operator, of) => {
            out.push_str(OPERATE);
            out.push_str(operator.word());
            out.push(':');
            out.push_str(of.word());
        }
        Kind::Same(ty) => {
            out.push_str(SAME);
            write_type(ty, out);
        }
        Kind::Flow(held) => flow::write(held, out),
        Kind::Refer(held) => refer::write(held, out),
        Kind::Service(held, of) => service::write(held, of, out),
        Kind::Listen(held) => listen::write(held, out),
        other => return gather::write(other, out),
    }
    true
}

fn referring(table: &[(Referring, &str)], word: &str) -> Option<Kind> {
    table.iter().find_map(|(make, prefix)| {
        let id = canonical(word.strip_prefix(prefix)?)?;
        Some(make(SymbolId::new(id)))
    })
}

/// Documents before the current schema call the number type `f32`.
const FORMER: &str = "f32";
const WIDE: &str = "f64";

/// The primitive type a word names in the dialect.
pub(super) fn primitive(word: &str, dialect: Dialect) -> Option<DataType> {
    if dialect.doubles() {
        return value(&TYPES, word);
    }
    if word == FORMER {
        return Some(DataType::Float);
    }
    value(&TYPES, word).filter(|ty| *ty != DataType::Float)
}

/// Whether the word of the kind states the width of its numbers.
pub(super) fn wide(kind: Kind) -> bool {
    name(&TYPED_KINDS, kind).is_some_and(|word| word.ends_with(WIDE))
}

fn typed(word: &str, dialect: Dialect) -> Option<Kind> {
    if dialect.doubles() {
        return value(&TYPED_KINDS, word);
    }
    let Some(stem) = word.strip_suffix(FORMER) else {
        return value(&TYPED_KINDS, word).filter(|_| !word.ends_with(WIDE));
    };
    let mut kinds = TYPED_KINDS.iter();
    let found = kinds.find(|(_, held)| held.strip_suffix(WIDE) == Some(stem));
    found.map(|(kind, _)| *kind)
}

/// The kind a record names, as far as the dialect of its document reaches.
pub(super) fn kind(word: &str, dialect: Dialect) -> Option<Kind> {
    let older = value(&KINDS, word)
        .or_else(|| typed(word, dialect))
        .or_else(|| parametric(word, dialect))
        .or_else(|| referring(&REFERRING, word));
    if older.is_some() || !dialect.extended() {
        return older;
    }
    if word == MERGE {
        return Some(Kind::Merge);
    }
    if let Some(kind) = valued(word, dialect).filter(|_| dialect.doubles()) {
        return Some(kind);
    }
    if let Some(ty) = word.strip_prefix(RELAY).filter(|_| dialect.interfaces()) {
        if ty == EXECUTION {
            return Some(Kind::Relay(None));
        }
        return Some(Kind::Relay(Some(read_type(ty, dialect)?)));
    }
    if let Some(ty) = word.strip_prefix(LITERAL) {
        let ty = read_type(ty, dialect).filter(|ty| !ty.is_primitive())?;
        return Some(Kind::Literal(ty));
    }
    let collection = gather::OPERATIONS.iter().find_map(|(operation, prefix)| {
        let ty = read_type(word.strip_prefix(prefix)?, dialect)?;
        operation
            .admits(ty)
            .then_some(Kind::Collection(*operation, ty))
    });
    collection.or_else(|| referring(&EXTENDED, word))
}

/// Append the name of `kind`. False if it has none.
pub(super) fn write_kind(kind: Kind, out: &mut String) -> bool {
    if write_parametric(kind, out) {
        return true;
    }
    if let Some(word) = name(&KINDS, kind).or_else(|| name(&TYPED_KINDS, kind)) {
        out.push_str(word);
        return true;
    }
    match kind {
        Kind::Merge => out.push_str(MERGE),
        Kind::Relay(ty) => {
            out.push_str(RELAY);
            match ty {
                Some(ty) => write_type(ty, out),
                None => out.push_str(EXECUTION),
            }
        }
        Kind::Literal(ty) => {
            out.push_str(LITERAL);
            write_type(ty, out);
        }
        Kind::Collection(operation, ty) => {
            let Some(prefix) = name(&gather::OPERATIONS, operation) else {
                return false;
            };
            out.push_str(prefix);
            write_type(ty, out);
        }
        other => {
            let Some(id) = other.symbol() else {
                return false;
            };
            let mut table = REFERRING.iter().chain(&EXTENDED).chain(&content::KINDS);
            let Some((_, prefix)) = table.find(|(make, _)| make(id) == other) else {
                return false;
            };
            out.push_str(prefix);
            out.push_str(&id.number().to_string());
        }
    }
    true
}

/// A pin told apart by its position, followed by it.
const SLOT: char = '#';

pub(super) fn pin(word: &str) -> Option<Pin> {
    if let Some(found) = value(&PINS, word) {
        return Some(found);
    }
    if let Some(at) = word.strip_prefix(SLOT) {
        return Some(Pin::Slot(u8::try_from(canonical(at)?).ok()?));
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
    if let Pin::Slot(at) = pin {
        out.push(SLOT);
        out.push_str(&at.to_string());
        return true;
    }
    let Some(word) = name(&PINS, pin) else {
        return false;
    };
    out.push_str(word);
    true
}

/// An identity in its one written form: decimal digits without a leading zero.
pub(super) fn canonical(digits: &str) -> Option<u32> {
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

pub(super) const PINS: [(Pin, &str); 37] = [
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
    (Pin::Index, "index"),
    (Pin::Key, "key"),
    (Pin::Found, "found"),
    (Pin::Item, "item"),
    (Pin::Target, "target"),
    (Pin::Fallback, "fallback"),
    (Pin::Minimum, "minimum"),
    (Pin::Maximum, "maximum"),
    (Pin::First, "first"),
    (Pin::Last, "last"),
    (Pin::Step, "step"),
    (Pin::Break, "break"),
    (Pin::Continue, "continue"),
    (Pin::Body, "body"),
    (Pin::Open, "open"),
    (Pin::Close, "close"),
    (Pin::Toggle, "toggle"),
    (Pin::Reset, "reset"),
    (Pin::Loop, "loop"),
    (Pin::Random, "random"),
    (Pin::Start, "start"),
    (Pin::Seed, "seed"),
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
