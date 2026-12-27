//! Questions about one document. Each answer is a detached copy with the stamp
//! of the file it was read from; nothing is built, run or written.

mod define;
mod kinds;
mod lists;
mod search;
mod symbols;
mod words;

use super::access::Workspace;
use super::contract::{Code, DocumentStamp, Refusal, Revision, Verb, object};
use super::params::Window;
use super::project::{Listed, read_document};
use builder::Json;
pub(super) use search::{finding, opened, sources};
pub(super) use symbols::entries;
use visual::authoring::Authoring;
use visual::document::{DocumentData, GraphId};
use visual::graph::{Session, SymbolId};
pub(super) use words::{
    count, graph as graph_json, pin as pin_json, port as port_json, role as role_name,
    symbol as symbol_json,
};

/// What is asked about a document.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Ask {
    Graphs(Window),
    Symbols(Window),
    Nodes(GraphId, Window),
    /// What can be added to the graph.
    Kinds(GraphId, Window),
    /// Of one node, or of every node of the graph.
    Pins(GraphId, Option<usize>, Window),
    Edges(GraphId, Window),
    Node(GraphId, usize),
    Symbol(SymbolId),
    References(SymbolId, Window),
    Diagnostics(Window),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Found {
    One(Json),
    Page {
        total: usize,
        offset: usize,
        items: Vec<Json>,
        /// The documents that had to be looked at and could not be read. Only
        /// an answer that takes other documents into account has it.
        unread: Option<Vec<Listed>>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Answer {
    pub(crate) verb: Verb,
    pub(crate) document: DocumentStamp,
    pub(crate) found: Found,
}

impl Answer {
    pub(crate) fn json(&self) -> Json {
        let document = self.document.json();
        match &self.found {
            Found::One(held) => object([("document", document), ("definition", held.clone())]),
            Found::Page {
                total,
                offset,
                items,
                unread,
            } => {
                let end = offset.saturating_add(items.len());
                let next = if end < *total { count(end) } else { Json::Null };
                let mut members = Vec::from([
                    (String::from("document"), document),
                    (String::from("total"), count(*total)),
                    (String::from("offset"), count(*offset)),
                    (String::from("next"), next),
                    (String::from("items"), Json::List(items.clone())),
                ]);
                if let Some(unread) = unread {
                    let unread = unread.iter().map(Listed::json).collect();
                    members.push((String::from("unread"), Json::List(unread)));
                }
                Json::Object(members)
            }
        }
    }
}

/// The page of `all` that `window` asks for.
fn page<T>(window: Window, all: &[T], show: impl FnMut(&T) -> Json) -> Found {
    let asked = all.iter().skip(window.offset).take(window.limit);
    Found::Page {
        total: all.len(),
        offset: window.offset,
        items: asked.map(show).collect(),
        unread: None,
    }
}

/// The same, of an answer that also had to read other documents.
fn told(found: Found, others: Vec<Listed>) -> Found {
    match found {
        Found::Page {
            total,
            offset,
            items,
            ..
        } => Found::Page {
            total,
            offset,
            items,
            unread: Some(others),
        },
        one @ Found::One(_) => one,
    }
}

/// What `describe_node` answers of one node.
pub(super) fn definition(held: &Authoring, graph: GraphId, node: usize) -> Result<Json, Refusal> {
    match define::node(held, session(held, graph)?, node)? {
        Found::One(held) => Ok(held),
        Found::Page { .. } => Err(missing("node")),
    }
}

fn missing(what: &str) -> Refusal {
    let message = ["The document has no such ", what].concat();
    Refusal::new(Code::NotFound, message)
}

pub(super) fn restore(path: &str, data: &DocumentData) -> Result<Authoring, Refusal> {
    Authoring::restore(data).map_err(|error| {
        let message = [path, ": ", error.message()].concat();
        Refusal::new(Code::Unreadable, message)
    })
}

fn session(held: &Authoring, graph: GraphId) -> Result<&Session, Refusal> {
    held.session(graph).ok_or_else(|| missing("graph"))
}

/// Answer `ask` about the document at `path`, which is refused when it is no
/// longer at the `expected` revision.
pub(crate) fn answer(
    workspace: &Workspace,
    verb: Verb,
    path: &str,
    expected: Option<Revision>,
    ask: Ask,
) -> Result<Answer, Refusal> {
    let (document, data) = read_document(workspace, path)?;
    if let Some(expected) = expected {
        document.expect(expected)?;
    }
    let held = restore(&document.path, &data)?;
    let found = match ask {
        Ask::Graphs(window) => lists::graphs(&held, window),
        Ask::Symbols(window) => symbols::list(&held, window),
        Ask::Nodes(graph, window) => lists::nodes(&held, session(&held, graph)?, window),
        Ask::Kinds(graph, window) => {
            session(&held, graph)?;
            kinds::list(&held, graph, window)
        }
        Ask::Pins(graph, node, window) => lists::pins(&held, session(&held, graph)?, node, window)?,
        Ask::Edges(graph, window) => lists::edges(&held, session(&held, graph)?, window),
        Ask::Node(graph, node) => define::node(&held, session(&held, graph)?, node)?,
        Ask::Symbol(symbol) => symbols::define(&held, symbol)?,
        Ask::References(symbol, window) => {
            search::references(workspace, (&document, &held), symbol, window)?
        }
        Ask::Diagnostics(window) => search::diagnostics(workspace, (&document, &held), window)?,
    };
    Ok(Answer {
        verb,
        document,
        found,
    })
}
