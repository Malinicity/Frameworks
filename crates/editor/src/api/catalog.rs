//! The stored catalog of the engine and of the project's extensions, as the
//! editor's Palette offers it: listed, described, and placed by `add_node`
//! through the same picks. No engine is started and nothing is written.

use super::access::Workspace;
use super::compile::Compiled;
use super::contract::{Code, DocumentStamp, Refusal, Verb, object, text};
use super::edit::refused;
use super::manifests::state;
use super::params::{Params, Window, wrong};
use super::project::{read_document, whole};
use super::query::{count, definition, port_json, restore};
use crate::studio::offers::{Deed, Offers, Pick, Seen};
use builder::Json;
use visual::authoring::{Authoring, Inherited, Refactor, Usage, Use};
use visual::catalog::{Availability, Form, Offer, Owner};
use visual::document::GraphId;
use visual::graph::{Position, SymbolId, Tie};
use visual::semantic::{NativeSort, Receiver, Symbols};

/// How every word of an entry starts, which tells it from a node kind.
pub(super) const PREFIX: &str = "catalog:";

const UNSTORED: &str = "No catalog of an engine is stored. In the editor, Tools > Sync Project \
                        Catalog stores one";

/// What the classes of the documents are called, which the engine knows too
/// once they are built.
fn ours(workspace: &Workspace) -> Vec<String> {
    // A document that cannot be read only leaves its names unfiltered.
    let held = whole(workspace);
    let documents = held.iter().flatten();
    let classes = documents.flat_map(|held| held.symbols().registered());
    classes.map(String::from).collect()
}

pub(super) fn open(workspace: &Workspace) -> Result<Offers, Refusal> {
    let unstored = || Refusal::new(Code::NotFound, UNSTORED);
    let store = state(workspace).ok_or_else(unstored)?.join("build");
    let project = workspace.folder().path();
    let cancel = &workspace.toolchain().cancel;
    Offers::stored(&store, project, &ours(workspace), cancel).ok_or_else(unstored)
}

/// Where the author would be: in `graph`, with `class` in the Inspector.
pub(super) fn seen(symbols: &Symbols, graph: GraphId, class: Option<SymbolId>) -> Seen<'_> {
    let written = symbols.function_of(symbols.home(graph));
    Seen {
        symbols,
        writing: written.and_then(|function| function.owner),
        inspected: class,
        wire: None,
    }
}

const fn verb_of(usage: Usage) -> &'static str {
    match usage {
        Usage::Get => "get",
        Usage::Set => "set",
        Usage::Call => "call",
        Usage::Emit => "emit",
        Usage::Handler => "handler",
        Usage::Await => "await",
        Usage::Listen(Tie::Connect { .. }) => "connect",
        Usage::Listen(Tie::Disconnect) => "disconnect",
        Usage::Listen(Tie::DisconnectAll) => "disconnect_all",
        Usage::Listen(Tie::Asks) => "is_connected",
    }
}

/// The member or class an entry uses, unless it is refused.
fn offer_of(pick: &Pick) -> Option<(&'static str, &Offer)> {
    match &pick.deed {
        Deed::Use(offer, usage) => Some((verb_of(*usage), offer)),
        Deed::Refactor(refactor) => match &**refactor {
            Refactor::Extend { base, .. } => Some(("extend", base)),
            Refactor::Take(offer) => Some(("type", offer)),
            Refactor::Override {
                inherited: Inherited::Offered(offer),
                ..
            } => Some(("override", offer)),
            _ => None,
        },
        Deed::Refused(_) => None,
    }
}

/// The word `add_node` takes for `pick`.
fn word(pick: &Pick) -> String {
    let Some((verb, offer)) = offer_of(pick) else {
        return [PREFIX, "unavailable:", &pick.owner, ".", &pick.label].concat();
    };
    let mut word = [PREFIX, verb, ":", &offer.owner.name].concat();
    if let Some((member, ..)) = &offer.member {
        word.push('.');
        word.push_str(member);
    }
    word
}

/// The entry that `kind` names where the author is.
pub(super) fn find(offers: &Offers, seen: &Seen<'_>, kind: &str) -> Result<Pick, Refusal> {
    let named = kind.strip_prefix(PREFIX);
    let named = named.and_then(|held| held.split_once(':'));
    let owner = named.map(|(_, held)| held.split_once('.').map_or(held, |(owner, _)| owner));
    let picks = owner.and_then(|owner| offers.of_owner(seen, owner));
    let mut picks = picks.into_iter().flatten();
    picks.find(|pick| word(pick) == kind).ok_or_else(|| {
        let why = [
            "The stored catalog offers no `",
            kind,
            "` in this graph. Handlers, overrides and extensions depend on its class, \
             which `class` can name",
        ];
        Refusal::new(Code::NotFound, why.concat())
    })
}

fn summary(pick: &Pick) -> Vec<(String, Json)> {
    let reason = match pick.deed {
        Deed::Refused(why) => text(why),
        _ => Json::Null,
    };
    let owner = offer_of(pick).map_or(pick.owner.as_str(), |(_, offer)| &offer.owner.name);
    let members = [
        ("kind", Json::Text(word(pick))),
        ("title", text(&pick.label)),
        ("owner", text(owner)),
        ("usable", Json::Bool(pick.is_usable())),
        ("reason", reason),
    ];
    let members = members.into_iter();
    members
        .map(|(name, held)| (String::from(name), held))
        .collect()
}

const fn sort_of(owner: &Owner) -> &'static str {
    match owner.sort {
        NativeSort::Class => "class",
        NativeSort::Singleton => "singleton",
        NativeSort::Builtin => "value_type",
        NativeSort::Utility => "global",
        NativeSort::Script { .. } => "project_class",
    }
}

/// The document a question is about, with its stamp.
fn asked(workspace: &Workspace, params: &mut Params) -> Result<Asked, Refusal> {
    let path = params.text("path")?;
    let graph = params.graph()?;
    let class = match params.take("class") {
        None => None,
        Some(held) => {
            let number = held.whole().and_then(|held| u32::try_from(held).ok());
            let number = number.ok_or_else(|| wrong("class", "the number of a declaration"))?;
            Some(SymbolId::new(number))
        }
    };
    let expected = params.revision()?;
    let (document, data) = read_document(workspace, &path)?;
    if let Some(expected) = expected {
        document.expect(expected)?;
    }
    let held = restore(&document.path, &data)?;
    if held.session(graph).is_none() {
        let why = "The document has no such graph";
        return Err(Refusal::new(Code::NotFound, why));
    }
    if class.is_some_and(|class| held.symbols().class(class).is_none()) {
        let why = "The document has no such class";
        return Err(Refusal::new(Code::NotFound, why));
    }
    Ok(Asked {
        document,
        held,
        graph,
        class,
    })
}

struct Asked {
    document: DocumentStamp,
    held: Authoring,
    graph: GraphId,
    class: Option<SymbolId>,
}

fn origin(document: &DocumentStamp, offers: &Offers) -> Vec<(&'static str, Json)> {
    Vec::from([
        ("document", document.json()),
        ("engine", text(offers.catalog().engine())),
        ("project_classes", Json::Bool(offers.holds_project())),
    ])
}

fn paged(window: Window, all: &[Json]) -> [(&'static str, Json); 4] {
    let page = all.iter().skip(window.offset).take(window.limit);
    let page: Vec<_> = page.cloned().collect();
    let end = window.offset.saturating_add(page.len());
    let next = if end < all.len() {
        count(end)
    } else {
        Json::Null
    };
    [
        ("total", count(all.len())),
        ("offset", count(window.offset)),
        ("next", next),
        ("items", Json::List(page)),
    ]
}

/// The classes of the catalog; with `text` what the Palette finds, and with
/// `owner` everything of one class.
pub(super) fn list(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let typed = params.optional_text("text")?;
    let owner = params.optional_text("owner")?;
    let window = params.window(workspace.limits().items)?;
    let asked = asked(workspace, &mut params)?;
    params.end()?;
    if typed.is_some() && owner.is_some() {
        return Err(wrong("owner", "given without `text`"));
    }
    let offers = open(workspace)?;
    let seen = seen(asked.held.symbols(), asked.graph, asked.class);
    let entries = |picks: Vec<Pick>| {
        let entries = picks.iter().map(|pick| Json::Object(summary(pick)));
        entries.collect::<Vec<_>>()
    };
    let all = match (typed, owner) {
        (Some(typed), _) => entries(offers.search(&seen, &typed)),
        (None, Some(owner)) => {
            let found = offers.of_owner(&seen, &owner);
            entries(found.ok_or_else(|| {
                let why = ["The stored catalog has no class ", &owner].concat();
                Refusal::new(Code::NotFound, why)
            })?)
        }
        (None, None) => {
            let owners = offers.catalog().owners().iter();
            let owners = owners.map(|owner| {
                object([
                    ("owner", text(&owner.name)),
                    ("sort", text(sort_of(owner))),
                    ("members", count(owner.members.len())),
                ])
            });
            owners.collect()
        }
    };
    let mut result = origin(&asked.document, &offers);
    result.extend(paged(window, &all));
    Ok(Compiled::of(Verb::ListCatalog, false, result))
}

/// What the engine states a member does.
fn effects(offers: &Offers, offer: &Offer) -> Json {
    let Some((name, _, form)) = &offer.member else {
        return Json::Null;
    };
    let owner = offers.catalog().owner(&offer.owner.name);
    let entry = owner.and_then(|owner| {
        let mut named = owner.named(name);
        Some((owner, named.find(|entry| entry.form == *form)?))
    });
    let cost = entry.and_then(|(owner, entry)| entry.cost(owner));
    let editor = entry.is_some_and(|(_, entry)| entry.availability == Availability::Editor);
    let mut members = Vec::from([(String::from("cost"), cost.map_or(Json::Null, text))]);
    members.push((String::from("editor_only"), Json::Bool(editor)));
    let mut say = |name: &str, held: Json| members.push((String::from(name), held));
    match form {
        Form::Method {
            receiver,
            overridable,
            reads,
            ..
        } => {
            say("member", text("method"));
            say("static", Json::Bool(*receiver == Receiver::Static));
            say("reads_only", Json::Bool(*reads));
            say("overridable", Json::Bool(*overridable));
        }
        Form::Property { setter, .. } => {
            say("member", text("property"));
            say("read_only", Json::Bool(setter.is_empty()));
        }
        Form::Signal { .. } => say("member", text("signal")),
        Form::Constant(_) => say("member", text("constant")),
    }
    Json::Object(members)
}

/// What using `pick` would put in the document: the pins of its node, or the
/// signature of the function an override makes. `held` is only a copy.
fn made(
    held: &mut Authoring,
    graph: GraphId,
    pick: Pick,
) -> Result<Vec<(&'static str, Json)>, Refusal> {
    let (refactor, placed) = match pick.deed {
        Deed::Use(offer, usage) => {
            let wanted = Use {
                offer: *offer,
                usage,
                graph,
                position: Position::new(0, 0),
                wire: None,
            };
            (Refactor::Use(Box::new(wanted)), true)
        }
        Deed::Refactor(refactor) => (*refactor, false),
        Deed::Refused(_) => return Ok(Vec::new()),
    };
    let plan = held.plan(&refactor).map_err(refused)?;
    let outcome = held.commit(plan).map_err(refused)?;
    if let Some(node) = outcome.node.filter(|_| placed) {
        let held = definition(held, graph, node.number())?;
        let part = |name: &str| match held.get(name) {
            Some(held) => held.clone(),
            None => Json::Null,
        };
        return Ok(Vec::from([
            ("node_title", part("title")),
            ("inputs", part("inputs")),
            ("outputs", part("outputs")),
        ]));
    }
    let symbols = held.symbols();
    let function = outcome.symbol.and_then(|id| symbols.function(id));
    Ok(function.map_or_else(Vec::new, |function| {
        let ports = |held: &[visual::semantic::Port]| {
            let ports = held.iter().map(|held| port_json(held, symbols));
            Json::List(ports.collect())
        };
        Vec::from([
            ("parameters", ports(&function.inputs)),
            ("results", ports(&function.outputs)),
        ])
    }))
}

/// One entry with its help, its effects and its pins.
pub(super) fn describe(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let kind = params.text("kind")?;
    let mut asked = asked(workspace, &mut params)?;
    params.end()?;
    let offers = open(workspace)?;
    let seen = seen(asked.held.symbols(), asked.graph, asked.class);
    let pick = find(&offers, &seen, &kind)?;
    let mut result = origin(&asked.document, &offers);
    let effects = offer_of(&pick).map_or(Json::Null, |(_, offer)| effects(&offers, offer));
    let mut entry = summary(&pick);
    entry.push((String::from("help"), text(&pick.help)));
    result.push(("entry", Json::Object(entry)));
    result.push(("effects", effects));
    result.extend(made(&mut asked.held, asked.graph, pick)?);
    Ok(Compiled::of(Verb::DescribeCatalog, false, result))
}
