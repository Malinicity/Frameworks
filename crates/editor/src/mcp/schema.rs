//! What one parameter of a tool holds, and the JSON schema that says it.

use super::edits::{EDITS, SCENE_EDITS};
use crate::api::{POINTS, number, object, text};
use builder::Json;
use settings::{ACTION, CAPACITIES, EVENT, LAYER_SETS};

mod settings;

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
    /// How Godot shows a member of a class, or `null` to stop showing it.
    ExportOrNull,
    /// The ports of one side of a signature.
    Ports,
    Edits,
    /// An object of texts, by name.
    Texts,
    /// One thing of the project, named by its document.
    Target,
    /// The documents one set of edits changes.
    Documents,
    /// The documents that a new name reaches besides those edited.
    Follows,
    /// The nodes a debug session stops at.
    Breakpoints,
    /// What is done after each stop.
    Steps,
    /// Changes to the input actions of the project.
    Actions,
    /// The capacities of the world of a game.
    Capacities,
    /// The names of the layers, by set and number.
    LayerNames,
    /// Display settings by the engine's key: a value, or null for the default.
    Display,
    /// Values of import options, by name: true or false, a number or a text.
    Options,
    /// The events of one of them.
    Events,
    /// A number with decimals.
    Decimal,
    /// Exactly this many numbers.
    Vector(usize),
    /// What `set_property` gives a property: its type and, but for nothing, its value.
    SceneValue,
    /// Cells of a `TileMapLayer`, each a short list of whole numbers.
    Cells,
    /// The rows of a ragdoll, one for each bone that becomes a body.
    Bones,
    /// Whatever the type beside it says.
    Any,
    /// The edits of a scene.
    SceneEdits,
    /// The actions and pointer moves a run is driven with.
    Inputs,
    /// The times of a run at which something is taken, in milliseconds.
    Times,
    /// The two ends of a way across navigation meshes: nodes or points.
    Route,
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

/// A value of a property of a scene.
const VALUE: [Param; 2] = [
    needed(
        "type",
        Kind::OneOf(&[
            "bool",
            "int",
            "float",
            "text",
            "bus",
            "texts",
            "numbers",
            "resource",
            "resources",
            "new",
            "node",
            "nodes",
            "nothing",
        ]),
    ),
    optional("value", Kind::Any),
];

/// How the Inspector of Godot edits a member; which members it takes depends
/// on `kind`.
const HINT: [Param; 10] = [
    needed(
        "kind",
        Kind::OneOf(&[
            "none",
            "range",
            "multiline",
            "file",
            "folder",
            "layers",
            "flags",
            "easing",
        ]),
    ),
    optional("min", Kind::Decimal),
    optional("max", Kind::Decimal),
    optional("step", Kind::Decimal),
    optional("suffix", Kind::Text),
    optional("below", Kind::Flag),
    optional("above", Kind::Flag),
    optional("filter", Kind::Text),
    optional(
        "layers",
        Kind::OneOf(&[
            "render_2d",
            "physics_2d",
            "navigation_2d",
            "render_3d",
            "physics_3d",
            "navigation_3d",
        ]),
    ),
    optional("names", Kind::Lines),
];

/// The edits of one document of a set.
const DOCUMENT: [Param; 3] = [
    needed("path", Kind::Text),
    needed("revision", Kind::Revision),
    needed("edits", Kind::Edits),
];

const FOLLOWED: [Param; 2] = [
    needed("path", Kind::Text),
    needed("revision", Kind::Revision),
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

fn exported(most: usize) -> Json {
    let params = [
        optional("name", Kind::Text),
        optional("group", Kind::TextOrNull),
        optional("subgroup", Kind::TextOrNull),
        optional("help", Kind::Text),
        optional("get", Kind::ReferenceOrNull),
        optional("set", Kind::ReferenceOrNull),
    ];
    let (mut properties, required) = taking(&params, most);
    properties.push(("hint", shape(&HINT, most)));
    let held = Json::Object(closed(properties, &required));
    object([("anyOf", Json::List(Vec::from([held, typed("null")])))])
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
        Kind::ExportOrNull => exported(most),
        Kind::Texts => object([
            ("type", text("object")),
            ("additionalProperties", typed("string")),
        ]),
        Kind::Ports => list(shape(&PORT, most)),
        Kind::Target => shape(&TARGET, most),
        Kind::Decimal => typed("number"),
        Kind::Events => list(shape(&EVENT, most)),
        Kind::Capacities => shape(&CAPACITIES, most),
        Kind::LayerNames => shape(&LAYER_SETS, most),
        Kind::Display => object([
            ("type", text("object")),
            (
                "additionalProperties",
                object([(
                    "type",
                    Json::List(Vec::from(["boolean", "number", "string", "null"].map(text))),
                )]),
            ),
        ]),
        Kind::Options => object([
            ("type", text("object")),
            (
                "additionalProperties",
                object([(
                    "type",
                    Json::List(Vec::from([text("boolean"), text("number"), text("string")])),
                )]),
            ),
        ]),
        Kind::Actions => list(shape(&ACTION, most)),
        Kind::Documents => some(shape(&DOCUMENT, most), most),
        Kind::Follows => some(shape(&FOLLOWED, most), most),
        // The steps of `run_game`, which checks each of them itself.
        Kind::Inputs => list(typed("object")),
        Kind::Times => object([
            ("type", text("array")),
            ("minItems", number(1)),
            ("maxItems", number(64)),
            (
                "items",
                object([
                    ("type", text("integer")),
                    ("minimum", number(0)),
                    ("maximum", number(600_000)),
                ]),
            ),
        ]),
        Kind::Breakpoints => some(shape(&BREAKPOINT, most), POINTS),
        Kind::Steps => object([
            ("type", text("array")),
            ("maxItems", number(POINTS as u64)),
            ("items", choice(&["continue", "over", "into", "out"])),
        ]),
        Kind::Vector(size) => object([
            ("type", text("array")),
            ("minItems", number(size as u64)),
            ("maxItems", number(size as u64)),
            ("items", typed("number")),
        ]),
        Kind::Route => {
            let point = object([
                ("type", text("array")),
                ("minItems", number(2)),
                ("maxItems", number(3)),
                ("items", typed("number")),
            ]);
            let end = object([("anyOf", Json::List(Vec::from([typed("string"), point])))]);
            let properties = Vec::from([("from", end.clone()), ("to", end)]);
            Json::Object(closed(properties, &["from", "to"]))
        }
        Kind::SceneValue => shape(&VALUE, most),
        Kind::Bones => list(object([
            ("type", text("object")),
            (
                "properties",
                object([
                    ("bone", typed("string")),
                    ("toward", typed("string")),
                    ("radius", typed("number")),
                    ("mass", typed("number")),
                    ("swing", typed("number")),
                    ("twist", typed("number")),
                ]),
            ),
        ])),
        Kind::Cells => list(object([
            ("type", text("array")),
            ("items", typed("integer")),
            ("minItems", number(5)),
            ("maxItems", number(6)),
        ])),
        Kind::Any => object([]),
        Kind::SceneEdits => {
            let each = SCENE_EDITS.iter();
            let each = each.map(|(op, params)| edit(op, false, params, most));
            let items = object([("anyOf", Json::List(each.collect()))]);
            some(items, most)
        }
        Kind::Edits => {
            let each = EDITS.iter();
            let each = each.map(|(op, creates, params)| edit(op, *creates, params, most));
            let items = object([("anyOf", Json::List(each.collect()))]);
            some(items, most)
        }
    }
}
