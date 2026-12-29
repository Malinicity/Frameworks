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
use visual::authoring::across::{self, Given, Step};
use visual::authoring::{Authoring, Refactor, Renaming};
use visual::document::{DocumentData, DocumentId};
use visual::graph::SymbolId;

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

impl Studio {
    fn spread_of(&self, symbol: SymbolId, new: &str) -> Result<Spread, String> {
        let front = self.workspace.document().ok_or("No document")?;
        if front.path().is_none() {
            return Err(String::from(UNSAVED));
        }
        let authoring = front.authoring();
        let old = super::search::Subject::name(authoring, symbol);
        let mut source = across::copy(authoring)?;
        let step = renaming(authoring, symbol, new);
        if !across::apply(&mut source, &step)? {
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
        let given = Given {
            source: &source,
            symbol,
            old: &old,
            new,
        };
        let held: Vec<&Authoring> = others.iter().map(|(_, held)| *held).collect();
        for (name, document) in &others {
            let failed = |why: &str| [*name, ": ", why].concat();
            let mut done = across::copy(document).map_err(failed)?;
            let steps = across::takes(&mut done, given, &held).map_err(failed)?;
            let held = *document;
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
