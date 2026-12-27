//! How an answer spells the things of a document: with the words the document
//! format has for them, and identities as numbers.

use super::super::contract::{number, object, text};
use builder::Json;
use visual::authoring::{Role, Severity};
use visual::document::{GraphId, literal_text, pin_word, type_word};
use visual::graph::{DataType, Endpoint, Literal, Pin, SymbolId, ValueType};
use visual::semantic::{Port, Symbols};

pub(in crate::api) fn count(held: usize) -> Json {
    number(held as u64)
}

pub(super) fn signed(held: i32) -> Json {
    Json::Number(held.to_string().into())
}

pub(super) fn optional(held: Option<&str>) -> Json {
    held.map_or(Json::Null, text)
}

pub(in crate::api) fn graph(held: GraphId) -> Json {
    number(held.number().into())
}

pub(in crate::api) fn symbol(held: SymbolId) -> Json {
    number(held.number().into())
}

pub(in crate::api) fn pin(held: Pin, symbols: &Symbols) -> Json {
    pin_word(held, &symbols.unknown).map_or(Json::Null, Json::Text)
}

pub(super) fn end(held: Endpoint, symbols: &Symbols) -> Json {
    object([
        ("node", count(held.node.number())),
        ("pin", pin(held.pin, symbols)),
    ])
}

/// The `type` of something and the `type_name` an author reads.
pub(super) fn types(held: ValueType, symbols: &Symbols) -> [(&'static str, Json); 2] {
    let (word, name) = match held {
        ValueType::Data(ty) => (type_word(ty), symbols.type_name(ty)),
        other => (String::from(other.label()), String::from(other.label())),
    };
    [("type", Json::Text(word)), ("type_name", Json::Text(name))]
}

pub(super) fn value(held: Option<&Literal>) -> Json {
    held.map_or(Json::Null, |held| Json::Text(literal_text(held)))
}

pub(super) fn data_types(held: DataType, symbols: &Symbols) -> [(&'static str, Json); 2] {
    types(ValueType::Data(held), symbols)
}

/// A parameter, a result or a field.
pub(in crate::api) fn port(held: &Port, symbols: &Symbols) -> Json {
    let [ty, name] = data_types(held.ty(), symbols);
    object([
        ("symbol", symbol(held.id)),
        ("name", text(&held.name)),
        ty,
        name,
        ("default", value(Some(&held.default))),
    ])
}

pub(in crate::api) const fn role(held: Role) -> &'static str {
    match held {
        Role::Declaration => "declaration",
        Role::Read => "read",
        Role::Write => "write",
        Role::Call => "call",
        Role::Entry => "entry",
        Role::Return => "return",
        Role::Construct => "construct",
        Role::Destructure => "destructure",
        Role::Branch => "branch",
        Role::Compare => "compare",
        Role::Emit => "emit",
        Role::Handle => "handle",
        Role::Expansion => "expansion",
        Role::Tunnel => "tunnel",
        Role::Value => "value",
        Role::Type => "type",
    }
}

pub(super) const fn severity(held: Severity) -> &'static str {
    match held {
        Severity::Error => "error",
        Severity::Warning => "warning",
    }
}
