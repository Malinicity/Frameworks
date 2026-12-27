//! What one parameter of a tool holds, and the JSON schema that says it.

use super::edits::EDITS;
use crate::api::{POINTS, number, object, text};
use builder::Json;

/// What one parameter holds.
#[derive(Clone, Copy)]
pub(super) enum Kind {
    Text,
    TextOrNull,
    Flag,
    /// A whole number that is not negative.
    Count,
    Whole,
    /// The items of one page.
    Limit,
    /// A whole number from 1 to this.
    UpTo(usize),
    Revision,
    /// A number, or the `@name` an earlier edit of the batch gave.
    Reference,
    /// One end of a connection.
    End,
    OneOf(&'static [&'static str]),
    /// A reference, or `null` for none.
    ReferenceOrNull,
    References,
    /// Lines of text.
    Lines,
    /// The ports of one side of a signature.
    Ports,
    Edits,
    /// An object of texts, by name.
    Texts,
    /// One thing of the project, named by its document.
    Target,
    /// The documents one set of edits changes.
    Documents,
    /// The nodes a debug session stops at.
    Breakpoints,
    /// What is done after each stop.
    Steps,
}

#[derive(Clone, Copy)]
pub(super) struct Param {
    pub(super) name: &'static str,
    pub(super) kind: Kind,
    pub(super) required: bool,
}

pub(super) const fn needed(name: &'static str, kind: Kind) -> Param {
    Param {
        name,
        kind,
        required: true,
    }
}

pub(super) const fn optional(name: &'static str, kind: Kind) -> Param {
    Param {
        name,
        kind,
        required: false,
    }
}

pub(super) fn typed(name: &str) -> Json {
    object([("type", text(name))])
}

fn choice(names: &[&str]) -> Json {
    let names = Json::List(names.iter().map(|name| text(name)).collect());
    object([("type", text("string")), ("enum", names)])
}

/// An object that takes these properties and no other.
pub(super) fn closed(properties: Vec<(&str, Json)>, required: &[&str]) -> Vec<(String, Json)> {
    let properties = properties
        .into_iter()
        .map(|(name, held)| (name.to_owned(), held));
    let required = required.iter().map(|name| text(name)).collect();
    Vec::from([
        (String::from("type"), text("object")),
        (
            String::from("properties"),
            Json::Object(properties.collect()),
        ),
        (String::from("required"), Json::List(required)),
        (String::from("additionalProperties"), Json::Bool(false)),
    ])
}

pub(super) fn taking(
    params: &[Param],
    most: usize,
) -> (Vec<(&'static str, Json)>, Vec<&'static str>) {
    let properties = params
        .iter()
        .map(|param| (param.name, schema(param.kind, most)));
    let required = params.iter().filter(|param| param.required);
    (
        properties.collect(),
        required.map(|param| param.name).collect(),
    )
}

fn shape(params: &[Param], most: usize) -> Json {
    let (properties, required) = taking(params, most);
    Json::Object(closed(properties, &required))
}

/// One port of a signature, as `set_signature` takes it.
const PORT: [Param; 5] = [
    optional("symbol", Kind::Reference),
    optional("name", Kind::Text),
    optional("type", Kind::Text),
    optional("value", Kind::Text),
    optional("execution", Kind::Flag),
];

/// A document, or a declaration, graph or node of it.
const TARGET: [Param; 4] = [
    needed("path", Kind::Text),
    optional("symbol", Kind::Count),
    optional("graph", Kind::Count),
    optional("node", Kind::Count),
];

/// A node to stop at.
const BREAKPOINT: [Param; 3] = [
    needed("path", Kind::Text),
    needed("graph", Kind::Count),
    needed("node", Kind::Count),
];

/// The edits of one document of a set.
const DOCUMENT: [Param; 3] = [
    needed("path", Kind::Text),
    needed("revision", Kind::Revision),
    needed("edits", Kind::Edits),
];

fn counting(most: usize) -> Json {
    object([
        ("type", text("integer")),
        ("minimum", number(1)),
        ("maximum", number(most as u64)),
    ])
}

fn list(items: Json) -> Json {
    object([("type", text("array")), ("items", items)])
}

fn some(items: Json, most: usize) -> Json {
    object([
        ("type", text("array")),
        ("minItems", number(1)),
        ("maxItems", number(most as u64)),
        ("items", items),
    ])
}

fn edit(op: &str, creates: bool, params: &[Param], most: usize) -> Json {
    let (mut properties, mut required) = taking(params, most);
    properties.push(("op", object([("const", text(op))])));
    required.push("op");
    if creates {
        properties.push(("as", typed("string")));
    }
    Json::Object(closed(properties, &required))
}

fn schema(kind: Kind, most: usize) -> Json {
    let count = || object([("type", text("integer")), ("minimum", number(0))]);
    match kind {
        Kind::Text => typed("string"),
        Kind::TextOrNull => object([(
            "type",
            Json::List(Vec::from([text("string"), text("null")])),
        )]),
        Kind::Flag => typed("boolean"),
        Kind::Count => count(),
        Kind::Whole => typed("integer"),
        Kind::Limit => counting(most),
        Kind::UpTo(bound) => counting(bound),
        Kind::Revision => {
            let hash = object([
                ("type", text("string")),
                ("pattern", text("^[0-9a-f]{16}$")),
            ]);
            let properties = Vec::from([("length", count()), ("hash", hash)]);
            Json::Object(closed(properties, &["length", "hash"]))
        }
        Kind::Reference => {
            let named = object([("type", text("string")), ("pattern", text("^@"))]);
            object([("anyOf", Json::List(Vec::from([count(), named])))])
        }
        Kind::End => {
            let node = schema(Kind::Reference, most);
            let properties = Vec::from([("node", node), ("pin", typed("string"))]);
            Json::Object(closed(properties, &["node", "pin"]))
        }
        Kind::OneOf(names) => choice(names),
        Kind::ReferenceOrNull => {
            let none = typed("null");
            let held = schema(Kind::Reference, most);
            object([("anyOf", Json::List(Vec::from([held, none])))])
        }
        Kind::References => list(schema(Kind::Reference, most)),
        Kind::Lines => list(typed("string")),
        Kind::Texts => object([
            ("type", text("object")),
            ("additionalProperties", typed("string")),
        ]),
        Kind::Ports => list(shape(&PORT, most)),
        Kind::Target => shape(&TARGET, most),
        Kind::Documents => some(shape(&DOCUMENT, most), most),
        Kind::Breakpoints => some(shape(&BREAKPOINT, most), POINTS),
        Kind::Steps => object([
            ("type", text("array")),
            ("maxItems", number(POINTS as u64)),
            ("items", choice(&["continue", "over", "into", "out"])),
        ]),
        Kind::Edits => {
            let each = EDITS.iter();
            let each = each.map(|(op, creates, params)| edit(op, *creates, params, most));
            let items = object([("anyOf", Json::List(each.collect()))]);
            some(items, most)
        }
    }
}
