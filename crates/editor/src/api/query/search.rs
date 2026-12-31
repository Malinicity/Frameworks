//! What takes more than one document to answer: who refers to a declaration,
//! and what a document lacks given the ones it takes from.

use super::super::access::Workspace;
use super::super::across::Across;
use super::super::check::judge;
use super::super::contract::{DocumentStamp, Refusal, object, text};
use super::super::params::Window;
use super::super::project::{Listed, documents, read_document};
use super::words::{count, graph, pin, role, severity, symbol};
use super::{Found, missing, page, restore, told};
use crate::named::finding_words;
use builder::Json;
use std::collections::BTreeSet;
use visual::authoring::{Authoring, Code, Diagnostic, Reference, Referent, Role};
use visual::document::{DocumentData, DocumentId};
use visual::graph::SymbolId;
use visual::semantic::Symbols;

/// The uses of `referent` in `held`. Where it is declared comes with them only
/// there.
fn uses(referent: &Referent, held: &Authoring) -> Vec<Reference> {
    let declares = matches!(referent, Referent::Declared(origin) if origin.document == held.id());
    let ids = held.identities(referent).into_iter();
    let all = ids.flat_map(|id| held.references(id));
    all.filter(|held| declares || held.role != Role::Declaration)
        .collect()
}

/// The other documents of the project, read one at a time, and those that
/// could not be.
fn others(
    workspace: &Workspace,
    home: &DocumentStamp,
    mut each: impl FnMut(DocumentStamp, Box<DocumentData>) -> Result<(), Refusal>,
) -> Result<Vec<Listed>, Refusal> {
    let mut unread = Vec::new();
    for listed in documents(workspace)? {
        let path = match listed {
            Ok(path) => path,
            Err(listed) => {
                unread.push(listed);
                continue;
            }
        };
        if path.eq_ignore_ascii_case(&home.path) {
            continue;
        }
        let read = read_document(workspace, &path).and_then(|(stamp, data)| each(stamp, data));
        if let Err(why) = read {
            unread.push(Listed {
                path,
                read: Err(why),
            });
        }
    }
    Ok(unread)
}

pub(super) fn references(
    workspace: &Workspace,
    (home, held): (&DocumentStamp, &Authoring),
    id: SymbolId,
    window: Window,
) -> Result<Found, Refusal> {
    if !held.symbols().declares(id) {
        return Err(missing("declaration"));
    }
    let referent = held.referent(id);
    let mut found: Vec<(DocumentStamp, Reference)> = uses(&referent, held)
        .into_iter()
        .map(|reference| (home.clone(), reference))
        .collect();
    let unread = others(workspace, home, |stamp, data| {
        let other = restore(&stamp.path, &data)?;
        let uses = uses(&referent, &other).into_iter();
        found.extend(uses.map(|reference| (stamp.clone(), reference)));
        Ok(())
    })?;
    let found = page(window, &found, |(stamp, reference)| {
        let mut members = match stamp.json() {
            Json::Object(members) => members,
            other => Vec::from([(String::from("path"), other)]),
        };
        let node = reference
            .node
            .map_or(Json::Null, |node| count(node.number()));
        members.extend([
            (String::from("role"), text(role(reference.role))),
            (
                String::from("graph"),
                reference.graph.map_or(Json::Null, graph),
            ),
            (String::from("node"), node),
        ]);
        Json::Object(members)
    });
    Ok(told(found, unread))
}

/// The documents `held` takes something from.
pub(in crate::api) fn sources(symbols: &Symbols) -> impl Iterator<Item = DocumentId> {
    let imports = symbols.imports.iter().map(|import| import.document);
    let borrowed = symbols.borrowed().into_iter();
    imports.chain(borrowed.map(|(_, origin)| origin.document))
}

/// The documents `held` takes from, directly or not, those that declare what it
/// or they name, and those that could not be read.
pub(in crate::api) fn opened(
    workspace: &Workspace,
    home: &DocumentStamp,
    held: &Authoring,
) -> Result<(Vec<Authoring>, Vec<Listed>), Refusal> {
    let mut wanted: BTreeSet<DocumentId> = sources(held.symbols()).collect();
    let mut read = Vec::new();
    let mut unread = Vec::new();
    let mut across = Across::default();
    let own = held.snapshot().map_err(|error| {
        Refusal::new(super::super::contract::Code::EditRefused, error.message())
    })?;
    across.seek(&own);
    across.hold(&own);
    // A tool or an excluded document is judged without what only a build of the game finds.
    let settings = &held.symbols().settings;
    let builds = !settings.tool && !settings.excluded;
    if !wanted.is_empty() || (builds && !across.is_empty()) {
        unread = others(workspace, home, |stamp, data| {
            read.push((stamp, data));
            Ok(())
        })?;
    }
    // Only what the document takes from or names, directly or not, is opened.
    let mut opened = Vec::new();
    loop {
        let next = read.iter().position(|(stamp, data)| {
            wanted.contains(&stamp.id) || builds && across.answered_by(data)
        });
        let Some(next) = next else {
            break;
        };
        let (stamp, data) = read.swap_remove(next);
        match restore(&stamp.path, &data) {
            Ok(other) => {
                wanted.extend(sources(other.symbols()));
                across.seek(&data);
                across.hold(&data);
                opened.push(other);
            }
            Err(why) => unread.push(Listed {
                path: stamp.path,
                read: Err(why),
            }),
        }
    }
    Ok((opened, unread))
}

/// What a finding says, naming the members an import was left without.
fn message(held: &Diagnostic, symbols: &Symbols) -> String {
    let import = held.symbol.and_then(|id| symbols.import(id));
    if let Some(import) = import.filter(|_| held.code == Code::WithheldMember) {
        let left = import.withheld.join(", ");
        return [held.code.message(), " Left out: ", &left, "."].concat();
    }
    finding_words(held, symbols)
}

/// One finding of the analysis as an answer states it.
pub(in crate::api) fn finding(held: &Diagnostic, symbols: &Symbols) -> Json {
    let node = held.node.map_or(Json::Null, |node| count(node.number()));
    let port = held.pin.map_or(Json::Null, |held| pin(held, symbols));
    object([
        ("code", text(held.code.id())),
        ("severity", text(severity(held.code.severity()))),
        ("message", text(&message(held, symbols))),
        ("graph", graph(held.graph)),
        ("node", node),
        ("pin", port),
        ("symbol", held.symbol.map_or(Json::Null, symbol)),
    ])
}

pub(super) fn diagnostics(
    workspace: &Workspace,
    (home, held): (&DocumentStamp, &Authoring),
    window: Window,
) -> Result<Found, Refusal> {
    let (opened, unread) = opened(workspace, home, held)?;
    let found = judge(held, &opened).found;
    let found = page(window, &found, Json::clone);
    Ok(told(found, unread))
}
