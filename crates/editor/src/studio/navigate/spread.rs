//! Renaming a declaration in every document of the project that takes it.
//!
//! What another document takes is followed by its identity, so a new name never
//! breaks it; it only goes on showing the old one. Here all of them take the
//! new name as one step: it is worked out on copies, shown, done in each
//! document with its own history, and saved as one set.

use crate::storage::Base;
use crate::studio::files::{After, Dialog};
use crate::studio::workspace::Binding;
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::PathBuf;
use visual::authoring::{Authoring, Refactor, Renaming, StructureError};
use visual::document::{DocumentData, DocumentId, GraphId};
use visual::graph::{GraphError, SymbolId};
use visual::semantic::relations::Subject;

#[derive(Clone, Debug)]
enum Step {
    Declaration(Box<Refactor>),
    /// Functions and macros are called what their graph is called.
    Graph(GraphId, String),
    /// Cells of tables that call it by name.
    Cells(Subject<'static>, String, String),
}

/// A document that is not open, to open it with what it will change.
#[derive(Clone, Debug)]
struct Far {
    data: Box<DocumentData>,
    path: PathBuf,
    base: Base,
}

#[derive(Clone, Debug)]
struct Change {
    document: DocumentId,
    name: String,
    far: Option<Far>,
    steps: Vec<Step>,
}

/// What a new name changes in the project.
#[derive(Clone, Debug)]
pub struct Spread {
    changes: Vec<Change>,
    pub title: String,
}

impl Spread {
    /// The documents it changes, and whether each is open now.
    pub fn documents(&self) -> impl Iterator<Item = (&str, bool)> {
        let changes = self.changes.iter();
        changes.map(|held| (held.name.as_str(), held.far.is_none()))
    }
}

const UNSAVED: &str = "Save this document in the project first";

fn copy(authoring: &Authoring) -> Result<Authoring, &'static str> {
    let data = authoring.snapshot().map_err(|error| error.message())?;
    Authoring::restore(&data).map_err(|error| error.message())
}

/// Do `step` in a copy. False when it changes nothing.
fn tried(authoring: &mut Authoring, step: &Step) -> Result<bool, &'static str> {
    let done = match step {
        Step::Graph(graph, name) => authoring.rename_graph(*graph, name),
        Step::Cells(subject, old, new) => {
            let renaming = Renaming {
                subject: *subject,
                old,
                new,
                calculations: &Default::default(),
            };
            let planned = authoring.plan_renamed(&renaming);
            planned.and_then(|plan| authoring.commit(plan).map(|_| ()))
        }
        Step::Declaration(refactor) => match authoring.plan(refactor) {
            Ok(plan) if plan.impact().is_destructive() => {
                return Err("it uses something that is no longer there; update it first");
            }
            Ok(plan) => authoring.commit(plan).map(|_| ()),
            Err(error) => Err(error),
        },
    };
    match done {
        Ok(()) => Ok(true),
        Err(StructureError::Graph(GraphError::NoChange)) => Ok(false),
        Err(error) => Err(error.message()),
    }
}

/// What gives `symbol` another name.
fn renaming(authoring: &Authoring, symbol: SymbolId, name: &str) -> Step {
    let symbols = authoring.symbols();
    let function = symbols.function(symbol).map(|held| held.graph);
    let body = function.or_else(|| Some(symbols.expansion(symbol)?.graph));
    let name = String::from(name);
    match body {
        Some(graph) => Step::Graph(graph, name),
        None if symbols.variable(symbol).is_some() => {
            Step::Declaration(Box::new(Refactor::RenameVariable { id: symbol, name }))
        }
        None => Step::Declaration(Box::new(Refactor::Rename { id: symbol, name })),
    }
}

/// What `authoring` does to say the new name of what it takes of `source`.
fn following(
    authoring: &mut Authoring,
    source: &Authoring,
    (symbol, old, new): (SymbolId, &str, &str),
    others: &[(&str, &Authoring)],
) -> Result<Vec<Step>, &'static str> {
    let find = |id: DocumentId| {
        if id == source.id() {
            return Some(source);
        }
        let mut others = others.iter().map(|(_, held)| *held);
        others.find(|held| held.id() == id)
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
            steps.push(Step::Declaration(Box::new(Refactor::Borrow(Box::new(
                loans,
            )))));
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
        if tried(authoring, &step)? {
            kept.push(step);
        }
    }
    Ok(kept)
}

impl Studio {
    fn spread_of(&self, symbol: SymbolId, new: &str) -> Result<Spread, String> {
        let front = self.workspace.document().ok_or("No document")?;
        if front.path().is_none() {
            return Err(String::from(UNSAVED));
        }
        let authoring = front.authoring();
        let old = super::search::Subject::name(authoring, symbol);
        let mut source = copy(authoring)?;
        let step = renaming(authoring, symbol, new);
        if !tried(&mut source, &step)? {
            return Err(String::from(
                "It has that name already. Type the new one in Name first.",
            ));
        }
        let mut changes = Vec::from([Change {
            document: front.id(),
            name: front.name().to_owned(),
            far: None,
            steps: Vec::from([step]),
        }]);
        let others = self.sources().map(|(_, name, held)| (name, held));
        let others: Vec<_> = others.filter(|(_, held)| held.id() != front.id()).collect();
        // Cells call it by name; where another document declares that name too they
        // may mean that one, and stay.
        let called = authoring.called(symbol);
        let called = called.filter(|(subject, old)| {
            let mut all = others.iter();
            !all.any(|(_, held)| held.declares_called(*subject, old))
        });
        for (name, held) in &others {
            let takes = |id: DocumentId| id == front.id();
            let lineage = held.symbols().imports.iter().flat_map(|held| &held.lineage);
            let mut lineage = lineage.map(|origin| origin.document);
            let takes = held.symbols().documents().any(takes) || lineage.any(takes);
            let failed = |why: &str| [*name, ": ", why].concat();
            let mut done = copy(held).map_err(failed)?;
            let steps = if takes {
                following(&mut done, &source, (symbol, &old, new), &others)
            } else {
                Ok(Vec::new())
            };
            let mut steps = steps.map_err(failed)?;
            if let Some((subject, old)) = called {
                let cells = Step::Cells(subject, old.to_owned(), new.to_owned());
                if tried(&mut done, &cells).map_err(failed)? {
                    steps.push(cells);
                }
            }
            if steps.is_empty() {
                continue;
            }
            let mut shut = self.travel.shelf.held.iter();
            let mut open = self.workspace.documents().iter();
            let far = match open.find(|open| open.id() == held.id()) {
                Some(open) if open.path().is_none() => return Err(failed(UNSAVED)),
                Some(_) => None,
                None => shut.find(|shut| shut.authoring.id() == held.id()),
            };
            changes.push(Change {
                document: held.id(),
                name: String::from(*name),
                far: far.map(|shut| Far {
                    data: Box::new(shut.data.clone()),
                    path: shut.path.clone(),
                    base: shut.base,
                }),
                steps,
            });
        }
        Ok(Spread {
            changes,
            title: [&old, "  →  ", new].concat(),
        })
    }

    /// Show what the new name would change, or just give it when nothing else
    /// in the project takes it.
    pub(super) fn ask_spread(&mut self, symbol: SymbolId, new: &str) -> Task<Message> {
        match self.spread_of(symbol, new) {
            Ok(spread) => {
                self.files.ask(Dialog::Spread(Box::new(spread)));
                Task::none()
            }
            Err(why) => {
                self.status = "It was not renamed · see Search";
                let row = super::Hit {
                    label: why,
                    place: None,
                };
                let title = String::from("The new name cannot be given");
                self.show_rows(title, Vec::from([row]))
            }
        }
    }

    /// The author agreed. Every document takes its change, and they are saved
    /// as one set; if that fails the files stay as they were and the documents
    /// stay open with the change, which each can undo.
    pub(in crate::studio) fn spread(&mut self, spread: Spread) -> Task<Message> {
        let front = self.workspace.active;
        let mut changed = Vec::new();
        for change in spread.changes {
            if let Some(far) = change.far {
                let binding = Binding {
                    path: far.path,
                    base: far.base,
                };
                let opened = self.workspace.adopt(&far.data, change.name, Some(binding));
                if let Err(error) = opened {
                    self.status = error.message();
                    return Task::none();
                }
            }
            let mut open = self.workspace.documents().iter();
            let key = open.find(|held| held.id() == change.document);
            let Some(key) = key.map(|held| held.key()) else {
                continue;
            };
            changed.push(key);
            for step in &change.steps {
                let done = match step {
                    Step::Graph(graph, name) => {
                        let tab = self.workspace.tab(key, graph.number());
                        self.workspace.rename_graph(tab, name)
                    }
                    Step::Cells(subject, old, new) => {
                        let renaming = Renaming {
                            subject: *subject,
                            old,
                            new,
                            calculations: &Default::default(),
                        };
                        let held = self.workspace.get(key);
                        match held.map(|held| held.authoring().plan_renamed(&renaming)) {
                            Some(Ok(plan)) => self.workspace.commit(key, plan).map(|_| ()),
                            Some(Err(error)) => Err(error),
                            None => Ok(()),
                        }
                    }
                    Step::Declaration(refactor) => {
                        let planned = self.workspace.get(key).map(|held| held.plan(refactor));
                        match planned {
                            Some(Ok(plan)) => self.workspace.commit(key, plan).map(|_| ()),
                            Some(Err(error)) => Err(error),
                            None => Ok(()),
                        }
                    }
                };
                if let Err(error) = done {
                    self.status = error.message();
                    return Task::none();
                }
            }
        }
        self.workspace.open(front);
        self.declarations.forget_buffers();
        self.refresh_selection_keeping_symbol();
        match self.save_set(|key| changed.contains(&key)) {
            Some(saving) => saving,
            None => self.save(front.document(), After::Stay),
        }
    }
}
