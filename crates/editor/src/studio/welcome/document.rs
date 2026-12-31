//! The first document of a project, made in memory and proved to be read back
//! before a byte of it is written. A new project and an adoption make their
//! classes the same way.

use crate::storage;
use crate::studio::build::project::library_name;
use std::path::Path;
use visual::authoring::{
    Authoring, HISTORY_RESERVE, Inherited, NODE_RESERVE, Outcome, Refactor, StructureError,
};
use visual::catalog::{Catalog, Form};
use visual::document::{DocumentId, GraphId, decode, encode};
use visual::graph::{GraphError, Kind, Session, SymbolId};
use visual::semantic::Settings;

const NO_LIBRARY: &str = "The functions of the new document have no free class name";
const NO_BASE: &str = "The catalog of the engine does not offer the base class";
const NO_HOOK: &str = "Godot Node._ready is unavailable";
const NOT_OVERRIDDEN: &str = "Cannot override Node._ready";
const UNSOUND: &str = "The new document did not read back as it was made";

/// A class to declare: its name, the engine class it extends and whether it
/// starts with its own `_ready`.
#[derive(Clone, Copy, Debug)]
pub(in crate::studio) struct Class<'a> {
    pub name: &'a str,
    pub base: &'a str,
    pub ready: bool,
}

#[derive(Debug)]
pub(in crate::studio) struct Built {
    /// The bytes that were read back, to publish as they are.
    pub bytes: Vec<u8>,
    pub id: DocumentId,
    /// The body of the first `_ready`, to show once the document is open.
    pub body: Option<GraphId>,
}

fn commit(authoring: &mut Authoring, refactor: &Refactor) -> Result<Outcome, &'static str> {
    let plan = authoring.plan(refactor).map_err(StructureError::message)?;
    authoring.commit(plan).map_err(StructureError::message)
}

fn declare(authoring: &mut Authoring, refactor: &Refactor) -> Result<SymbolId, &'static str> {
    commit(authoring, refactor)?.symbol.ok_or(UNSOUND)
}

/// The symbol of the engine class `name`, taken from the catalog once.
fn engine_class(
    catalog: &Catalog,
    authoring: &mut Authoring,
    name: &str,
) -> Result<SymbolId, &'static str> {
    if let Some(held) = authoring.symbols().native_named(name) {
        return Ok(held.id);
    }
    let offer = catalog.offer_class(name).ok_or(NO_BASE)?;
    declare(authoring, &Refactor::Take(Box::new(offer)))
}

/// Give `class` its own `_ready`, empty, and name the function and its body.
fn override_ready(
    catalog: &Catalog,
    authoring: &mut Authoring,
    class: SymbolId,
) -> Result<(SymbolId, GraphId), &'static str> {
    let (owner, entry) = catalog
        .member("Node", "_ready", |form| matches!(form, Form::Method { .. }))
        .ok_or(NO_HOOK)?;
    let offer = catalog.offer(owner, entry).ok_or(NOT_OVERRIDDEN)?;
    let inherited = Inherited::Offered(Box::new(offer));
    let made = commit(authoring, &Refactor::Override { class, inherited })?;
    made.symbol.zip(made.graph).ok_or(UNSOUND)
}

fn entered(authoring: &Authoring, function: SymbolId, body: GraphId) -> bool {
    authoring.session(body).is_some_and(|session| {
        let entries = session.graph().nodes();
        entries
            .filter(|node| node.kind() == Kind::Entry(function))
            .count()
            == 1
    })
}

/// A new document to be kept at `file`, with its own identity, that declares
/// `classes` beside an Event Graph and has the class of its functions from the
/// first byte, named like the file. Classes take a catalog. Any refusal gives
/// no document at all.
pub(in crate::studio) fn build(
    catalog: Option<&Catalog>,
    file: &Path,
    classes: &[Class<'_>],
) -> Result<Built, &'static str> {
    let session = Session::new(NODE_RESERVE, HISTORY_RESERVE).map_err(GraphError::message)?;
    let graphs = [("Event Graph".into(), session)];
    let mut authoring =
        Authoring::new(storage::new_identity(), graphs).map_err(StructureError::message)?;
    let mut hooks = Vec::new();
    for wanted in classes {
        let id = declare(&mut authoring, &Refactor::CreateClass)?;
        let name = String::from(wanted.name);
        commit(&mut authoring, &Refactor::Rename { id, name })?;
        let catalog = catalog.ok_or(NO_BASE)?;
        let base = Some(engine_class(catalog, &mut authoring, wanted.base)?);
        commit(&mut authoring, &Refactor::Reparent { class: id, base })?;
        if wanted.ready {
            hooks.push(override_ready(catalog, &mut authoring, id)?);
        }
    }
    let symbols = authoring.symbols();
    let library = library_name(file, symbols, catalog).ok_or(NO_LIBRARY)?;
    let settings = Settings {
        library: Some(library),
        ..symbols.settings.clone()
    };
    commit(&mut authoring, &Refactor::Configure(settings))?;
    let data = authoring.snapshot().map_err(GraphError::message)?;
    let text = encode(&data).map_err(|error| error.problem.message())?;
    let held = decode(&text).map_err(|error| error.problem.message())?;
    let read = Authoring::restore(&held).map_err(|error| error.message())?;
    let same = read.id() == authoring.id()
        && read.symbols() == authoring.symbols()
        && read.graphs().eq(authoring.graphs())
        && hooks
            .iter()
            .all(|(function, body)| entered(&read, *function, *body));
    if !same {
        return Err(UNSOUND);
    }
    Ok(Built {
        bytes: text.into_bytes(),
        id: authoring.id(),
        body: hooks.first().map(|(_, body)| *body),
    })
}

#[cfg(test)]
pub(in crate::studio) mod tests;
