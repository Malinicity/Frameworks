//! The tools and their input schemas: one for each verb of the interface, with
//! the parameters that verb takes. The interface checks them; this only says
//! them to a client.

use super::edits::EDITS;
use crate::api::{VERSION, Verb, Workspace, number, object, text};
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

const PATH: Param = needed("path", Kind::Text);
const REVISION: Param = optional("revision", Kind::Revision);
const OFFSET: Param = optional("offset", Kind::Count);
const LIMIT: Param = optional("limit", Kind::Limit);
const GRAPH: Param = needed("graph", Kind::Count);
const SYMBOL: Param = needed("symbol", Kind::Count);
const PROFILE: Param = needed("profile", Kind::OneOf(&["debug", "release"]));

pub(super) const fn params(verb: Verb) -> &'static [Param] {
    match verb {
        Verb::DescribeProject => &[],
        Verb::ListGraphs | Verb::ListSymbols | Verb::ReadDiagnostics => {
            &[PATH, REVISION, OFFSET, LIMIT]
        }
        Verb::Validate => &[PATH, REVISION],
        Verb::ListNodes | Verb::ListNodeKinds | Verb::ListEdges => {
            &[PATH, GRAPH, REVISION, OFFSET, LIMIT]
        }
        Verb::ListPins => {
            &const {
                [
                    PATH,
                    GRAPH,
                    optional("node", Kind::Count),
                    REVISION,
                    OFFSET,
                    LIMIT,
                ]
            }
        }
        Verb::DescribeNode => &const { [PATH, GRAPH, needed("node", Kind::Count), REVISION] },
        Verb::ListCatalog => {
            &const {
                [
                    PATH,
                    GRAPH,
                    optional("text", Kind::Text),
                    optional("owner", Kind::Text),
                    optional("class", Kind::Count),
                    REVISION,
                    OFFSET,
                    LIMIT,
                ]
            }
        }
        Verb::DescribeCatalog => {
            &const {
                [
                    PATH,
                    GRAPH,
                    needed("kind", Kind::Text),
                    optional("class", Kind::Count),
                    REVISION,
                ]
            }
        }
        Verb::Diff => &const { [PATH, needed("against", Kind::Text), REVISION, OFFSET, LIMIT] },
        Verb::DescribeSymbol => &[PATH, SYMBOL, REVISION],
        Verb::FindReferences => &[PATH, SYMBOL, REVISION, OFFSET, LIMIT],
        Verb::CreateDocument => {
            &const {
                [
                    PATH,
                    optional("graph", Kind::Text),
                    optional("dry_run", Kind::Flag),
                ]
            }
        }
        Verb::EditDocument => {
            &const {
                [
                    PATH,
                    needed("revision", Kind::Revision),
                    needed("edits", Kind::Edits),
                    optional("dry_run", Kind::Flag),
                    optional("confirm", Kind::Flag),
                    optional("upgrade", Kind::Flag),
                ]
            }
        }
        Verb::Compile => {
            &const {
                [
                    optional("target", Kind::OneOf(&["game", "tools"])),
                    OFFSET,
                    LIMIT,
                ]
            }
        }
        Verb::Build => &[PROFILE],
        Verb::Publish => &const { [PROFILE, optional("accept_changes", Kind::Text)] },
        Verb::Export => {
            &const {
                [
                    PROFILE,
                    needed("preset", Kind::Text),
                    optional("output", Kind::Text),
                    optional("replace", Kind::Flag),
                    optional("accept_changes", Kind::Text),
                    optional("dry_run", Kind::Flag),
                    optional("content_hash", Kind::Text),
                ]
            }
        }
        Verb::ListTools => &[OFFSET, LIMIT],
        Verb::RunTool => {
            &const {
                [
                    needed("class", Kind::Text),
                    needed("function", Kind::Text),
                    optional("arguments", Kind::Texts),
                    optional("scene", Kind::Text),
                    optional("nodes", Kind::Lines),
                    optional("profile", Kind::OneOf(&["debug", "release"])),
                    optional("apply", Kind::Flag),
                    optional("proposal", Kind::Text),
                ]
            }
        }
    }
}

const fn about(verb: Verb) -> &'static str {
    match verb {
        Verb::DescribeProject => "The documents of the project, each with its revision.",
        Verb::ListGraphs => "The graphs of a document.",
        Verb::ListSymbols => "The declarations of a document.",
        Verb::ListNodes => "The nodes of a graph.",
        Verb::ListNodeKinds => "What can be added to a graph, with the word add_node takes.",
        Verb::ListCatalog => {
            "The stored catalog of the engine and of the project's extensions: its classes, what text finds or all of one owner, with the words add_node takes."
        }
        Verb::DescribeCatalog => "One entry of the catalog with its help, effects and pins.",
        Verb::Diff => "What differs from an older version of a document to the one at path.",
        Verb::ListPins => "The pins of a graph, or of one of its nodes.",
        Verb::ListEdges => "The connections of a graph.",
        Verb::DescribeNode => "One node with its values and pins.",
        Verb::DescribeSymbol => "One declaration.",
        Verb::FindReferences => "Where a declaration is used.",
        Verb::ReadDiagnostics => "What is wrong with a document.",
        Verb::Validate => "Whether a document compiles, and where it does not.",
        Verb::CreateDocument => "Write a new document of one empty graph.",
        Verb::EditDocument => {
            "Change a document by a batch of edits, all or none, from the revision it was read at. An edit that takes content away needs confirm; dry_run says what it would do."
        }
        Verb::Compile => "Compile the whole project in memory. Nothing runs or is written.",
        Verb::Build => "Build the library of the project with Cargo and the engine.",
        Verb::Publish => "Build the project and write its library into it.",
        Verb::Export => {
            "Build the project, write its library into it and package the game by one of its export presets, into a file of the project. replace says a file there may be replaced; dry_run writes nothing."
        }
        Verb::ListTools => "The tools of the editor the project holds, with their parameters.",
        Verb::RunTool => {
            "Build the tools of the project and say what one would change. It changes nothing unless apply is true, which also takes the proposal of that answer and cannot be undone."
        }
    }
}

fn typed(name: &str) -> Json {
    object([("type", text(name))])
}

fn choice(names: &[&str]) -> Json {
    let names = Json::List(names.iter().map(|name| text(name)).collect());
    object([("type", text("string")), ("enum", names)])
}

/// An object that takes these properties and no other.
fn closed(properties: Vec<(&str, Json)>, required: &[&str]) -> Vec<(String, Json)> {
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

fn taking(params: &[Param], most: usize) -> (Vec<(&'static str, Json)>, Vec<&'static str>) {
    let properties = params
        .iter()
        .map(|param| (param.name, schema(param.kind, most)));
    let required = params.iter().filter(|param| param.required);
    (
        properties.collect(),
        required.map(|param| param.name).collect(),
    )
}

/// One port of a signature, as `set_signature` takes it.
const PORT: [Param; 5] = [
    optional("symbol", Kind::Reference),
    optional("name", Kind::Text),
    optional("type", Kind::Text),
    optional("value", Kind::Text),
    optional("execution", Kind::Flag),
];

fn list(items: Json) -> Json {
    object([("type", text("array")), ("items", items)])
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
        Kind::Limit => object([
            ("type", text("integer")),
            ("minimum", number(1)),
            ("maximum", number(most as u64)),
        ]),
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
        Kind::Ports => {
            let (properties, required) = taking(&PORT, most);
            list(Json::Object(closed(properties, &required)))
        }
        Kind::Edits => {
            let each = EDITS.iter();
            let each = each.map(|(op, creates, params)| edit(op, *creates, params, most));
            let items = object([("anyOf", Json::List(each.collect()))]);
            object([
                ("type", text("array")),
                ("minItems", number(1)),
                ("maxItems", number(most as u64)),
                ("items", items),
            ])
        }
    }
}

/// The schema of the arguments of `verb`, named with the version of the
/// interface they are read by.
fn input(verb: Verb, most: usize) -> Json {
    let (mut properties, required) = taking(params(verb), most);
    let version = object([("type", text("integer")), ("const", number(VERSION))]);
    properties.push(("version", version));
    let id = [
        "urn:frameworks:tool:",
        verb.name(),
        ":",
        &VERSION.to_string(),
    ];
    let mut members = closed(properties, &required);
    members.insert(0, (String::from("$id"), Json::Text(id.concat())));
    Json::Object(members)
}

/// Whether the session was given everything `verb` takes.
fn granted(workspace: &Workspace, verb: Verb) -> bool {
    let mut needed = verb.permissions().iter();
    needed.all(|permission| workspace.require(*permission).is_ok())
}

/// The tools of the session, in an order that does not change.
pub(super) fn listed(workspace: &Workspace) -> Json {
    let most = workspace.limits().items;
    let verbs = Verb::ALL.into_iter();
    let verbs = verbs.filter(|verb| granted(workspace, *verb));
    let tools = verbs.map(|verb| {
        object([
            ("name", text(verb.name())),
            ("description", text(about(verb))),
            ("inputSchema", input(verb, most)),
        ])
    });
    Json::List(tools.collect())
}
