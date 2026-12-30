//! What a new name given in one document asks of the others of a project. The window and
//! the interface both work it out here. Nothing is read or written, and only a document
//! handed over to be changed, which is a copy, is changed.

use super::Renaming;
use crate::authoring::{Authoring, Plan, Refactor, StructureError};
use crate::document::{DocumentId, GraphId};
use crate::graph::{GraphError, SymbolId};
use crate::semantic::relations::{Calculations, Subject, functions_named};

/// A copy of the document, with a history of its own.
pub fn copy(authoring: &Authoring) -> Result<Authoring, &'static str> {
    let data = authoring.snapshot().map_err(|error| error.message())?;
    Authoring::restore(&data).map_err(|error| error.message())
}

/// The functions that the tables of these documents name.
pub fn calculations<'a>(documents: impl IntoIterator<Item = &'a Authoring>) -> Calculations {
    let documents = documents.into_iter();
    let named = documents.flat_map(|held| functions_named(held.symbols()));
    named.collect()
}

/// The change a document takes when something gets another name; none where nothing
/// there names it.
pub fn following(
    held: &Authoring,
    renaming: &Renaming<'_>,
) -> Result<Option<Plan>, StructureError> {
    match held.plan_renamed(renaming) {
        Ok(plan) => Ok(Some(plan)),
        Err(StructureError::Graph(GraphError::NoChange)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether cells may mean something else: where another document declares the name too,
/// they stay as they are. A row of a structure is always the one of its table; a
/// `@Table.Row.column` cell can mean a table of the same name elsewhere.
pub fn meant_elsewhere<'a>(
    others: impl IntoIterator<Item = &'a Authoring>,
    subject: Subject<'_>,
    old: &str,
) -> bool {
    let mut others = others.into_iter();
    subject.rows_of().is_none() && others.any(|held| held.declares_called(subject, old))
}

/// Plan what follows in `others` from a new name. Each plan goes with the key of its
/// document. Nothing is changed.
pub fn followers<K: Clone>(
    others: &[(K, &Authoring)],
    renaming: &Renaming<'_>,
) -> Result<Vec<(K, Plan)>, StructureError> {
    let mut found = Vec::new();
    let documents = others.iter().map(|(_, held)| *held);
    if meant_elsewhere(documents, renaming.subject, renaming.old) {
        return Ok(found);
    }
    for (key, held) in others {
        if let Some(plan) = following(held, renaming)? {
            found.push((key.clone(), plan));
        }
    }
    Ok(found)
}

/// One thing a document does to say a new name given in another.
#[derive(Clone, Debug)]
pub enum Step {
    Declaration(Box<Refactor>),
    /// Functions and macros are called what their graph is called.
    Graph(GraphId, String),
    /// Cells of tables that call it by name.
    Cells(Subject<'static>, String, String),
}

/// Do `step` in a copy. False when it changes nothing.
pub fn apply(authoring: &mut Authoring, step: &Step) -> Result<bool, &'static str> {
    let done = match step {
        Step::Graph(graph, name) => authoring.rename_graph(*graph, name),
        Step::Cells(subject, old, new) => {
            let renaming = Renaming {
                subject: *subject,
                old,
                new,
                calculations: &Calculations::new(),
            };
            let planned = authoring.plan_renamed(&renaming);
            planned.and_then(|plan| authoring.commit(plan).map(drop))
        }
        Step::Declaration(refactor) => match authoring.plan(refactor) {
            Ok(plan) if plan.impact().is_destructive() => {
                return Err("it uses something that is no longer there; update it first");
            }
            Ok(plan) => authoring.commit(plan).map(drop),
            Err(error) => Err(error),
        },
    };
    match done {
        Ok(()) => Ok(true),
        Err(StructureError::Graph(GraphError::NoChange)) => Ok(false),
        Err(error) => Err(error.message()),
    }
}

/// A declaration that has a new name in the document that declares it.
#[derive(Clone, Copy)]
pub struct Given<'a> {
    /// The document that declares it, with the new name already.
    pub source: &'a Authoring,
    pub symbol: SymbolId,
    pub old: &'a str,
    pub new: &'a str,
}

/// What `authoring` does to say the new name of what it takes of the source.
fn imports(
    authoring: &mut Authoring,
    given: Given<'_>,
    others: &[&Authoring],
) -> Result<Vec<Step>, &'static str> {
    let Given {
        source,
        symbol,
        old,
        new,
    } = given;
    let find = |id: DocumentId| {
        if id == source.id() {
            return Some(source);
        }
        others.iter().copied().find(|held| held.id() == id)
    };
    let mut steps = Vec::new();
    let held = authoring.symbols().borrowed();
    let own = held.iter().filter(|(_, at)| at.document == source.id());
    for (id, at) in own {
        let symbols = authoring.symbols();
        let lent = symbols.import(*id).is_none()
            && (symbols.structure(*id).is_some()
                || symbols.enumeration(*id).is_some()
                || symbols.expansion(*id).is_some());
        if lent {
            let loans = source.lend(&[at.symbol]).map_err(|error| error.message())?;
            let loans = Box::new(loans);
            steps.push(Step::Declaration(Box::new(Refactor::Borrow(loans))));
        }
    }
    for import in &authoring.symbols().imports {
        let is_it = import.document == source.id() && import.symbol == Some(symbol);
        if is_it && *import.name == *old {
            let (id, name) = (import.id, String::from(new));
            steps.push(Step::Declaration(Box::new(Refactor::Rename { id, name })));
        }
        let interface = authoring.interface_of(import.id, find);
        if let Some(interface) = interface.filter(|held| !held.matches(import)) {
            let id = import.id;
            let update = Refactor::UpdateImport { id, interface };
            steps.push(Step::Declaration(Box::new(update)));
        }
    }
    let mut kept = Vec::new();
    for step in steps {
        if apply(authoring, &step)? {
            kept.push(step);
        }
    }
    Ok(kept)
}

/// Do in `done`, a copy of a document, all it does to say a new name: what it takes of
/// the source by identity, and the cells that call it by name. `others` are the documents
/// of the project but the source, `done` as it was among them. The steps are returned.
pub fn takes(
    done: &mut Authoring,
    given: Given<'_>,
    others: &[&Authoring],
) -> Result<Vec<Step>, &'static str> {
    let source = given.source;
    let from = |id: DocumentId| id == source.id();
    let symbols = done.symbols();
    let lineage = symbols.imports.iter().flat_map(|held| &held.lineage);
    let mut lineage = lineage.map(|origin| origin.document);
    let taken = symbols.documents().any(from) || lineage.any(from);
    let mut steps = if taken {
        imports(done, given, others)?
    } else {
        Vec::new()
    };
    let called = source.called(given.symbol).map(|(subject, _)| subject);
    let elsewhere = |subject| meant_elsewhere(others.iter().copied(), subject, given.old);
    if let Some(subject) = called.filter(|subject| !elsewhere(*subject)) {
        let cells = Step::Cells(subject, given.old.into(), given.new.into());
        if apply(done, &cells)? {
            steps.push(cells);
        }
    }
    Ok(steps)
}
