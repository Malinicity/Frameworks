//! The rows of the tables of every document of the project: what a dialogue or a state tree
//! can name, and what follows when something the tables name gets another name.

use crate::storage::{self, Disk};
use crate::studio::Studio;
use crate::studio::build::Line;
use crate::studio::workspace::{Binding, Document, Linked, MAX_DOCUMENTS};
use builder::Level;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use visual::authoring::{Authoring, Plan, Renaming, StructureError};
use visual::graph::{GraphError, SymbolId};
use visual::semantic::relations::{Calculations, Subject, functions_named};
use visual::semantic::{RowIndex, RowKind, RowRef, Symbols};

const TOO_MANY: &str = "Close some documents: more of them use that name than can be opened";
const UNREAD: &str = "It was not renamed: a document of the project could not be read";

/// What a field says of the row it holds when the list of its table does not offer it.
pub fn lost_row(rows: &RowIndex, kind: RowKind, held: &RowRef) -> String {
    let said = match held.number() {
        Some(number) if rows.name(kind, number).is_some() => " (choose a row)",
        _ => " (no such row)",
    };
    [&held.to_string(), said].concat()
}

/// The change a document takes when something gets another name; none where nothing
/// there names it. Anything else that keeps it from following is said.
fn following_of(held: &Authoring, renaming: &Renaming<'_>) -> Result<Option<Plan>, &'static str> {
    match held.plan_renamed(renaming) {
        Ok(plan) => Ok(Some(plan)),
        Err(StructureError::Graph(GraphError::NoChange)) => Ok(None),
        Err(error) => Err(error.message()),
    }
}

/// What a rename does in the documents beside the one that renames.
#[derive(Default)]
struct Following {
    /// Those open, each with its change.
    open: Vec<(u64, Plan)>,
    /// Those closed that use the name.
    closed: Vec<PathBuf>,
    /// The functions that the tables of the project name.
    calculations: Calculations,
}

impl Studio {
    /// The open documents of the project of the active one, itself included. Without a
    /// project a document stands alone.
    pub(in crate::studio) fn project_documents(&self) -> Vec<&Document> {
        let active = self.workspace.document();
        let folder = self.project_folder();
        let folder = folder.filter(|folder| {
            let path = active.and_then(Document::path);
            path.is_some_and(|path| folder.admits(path))
        });
        let Some(folder) = folder else {
            return active.into_iter().collect();
        };
        let open = self.workspace.documents().iter();
        open.filter(|held| held.path().is_some_and(|path| folder.admits(path)))
            .collect()
    }

    /// The tables of the project: those of the open documents first, then those of the
    /// closed ones as they were when the content was chosen.
    pub(in crate::studio) fn project_rows(&self) -> RowIndex {
        let open = self.project_documents().into_iter();
        let open = open.map(|held| held.authoring().symbols());
        RowIndex::of(open.chain(&self.contents.elsewhere))
    }

    /// The symbols of the document that declares the table of events.
    pub(in crate::studio) fn event_symbols(&self) -> Option<&Symbols> {
        let open = self.project_documents().into_iter();
        let open = open.map(|held| held.authoring().symbols());
        open.chain(&self.contents.elsewhere).find(|symbols| {
            let tables = symbols.contents.iter().filter_map(|held| held.table());
            tables.filter(|table| table.source.is_here()).any(|table| {
                let structure = symbols.structure(table.of);
                structure.is_some_and(|held| &*held.name == "Event")
            })
        })
    }

    /// The closed documents of the project, read.
    fn closed_documents(&self) -> Result<Vec<(PathBuf, Authoring)>, String> {
        let active = self.workspace.document().and_then(Document::path);
        let folder = self.project_folder();
        let folder = folder.filter(|folder| active.is_some_and(|path| folder.admits(path)));
        let Some(folder) = folder else {
            return Ok(Vec::new());
        };
        let documents = self.workspace.documents().iter();
        let open: Vec<PathBuf> = documents
            .filter_map(|held| held.path().map(PathBuf::from))
            .collect();
        let read = folder.closed(&open, &AtomicBool::new(false))?;
        read.into_iter()
            .map(|(held, data)| {
                let restored = Authoring::restore(&data);
                restored
                    .map(|authoring| (held.path.clone(), authoring))
                    .map_err(|error| {
                        [&storage::display(&held.path), ": ", error.message()].concat()
                    })
            })
            .collect()
    }

    /// Read the tables of the closed documents for the panel of a dialogue or a tree.
    pub(in crate::studio) fn read_elsewhere(&mut self) {
        match self.closed_documents() {
            Ok(closed) => {
                let symbols = closed.iter().map(|(_, held)| held.symbols().clone());
                self.contents.elsewhere = symbols.collect();
            }
            Err(why) => self.build.lines.push(Line {
                level: Level::Warning,
                text: ["The rows of a closed document are not offered: ", &why].concat(),
                target: None,
            }),
        }
    }

    /// Plan what follows from `old` being called `new`, in every document but the one of
    /// `from`. Nothing is changed.
    fn following(
        &self,
        from: u64,
        (subject, old, new): (Subject<'_>, &str, &str),
    ) -> Result<Following, &'static str> {
        let project = self.project_documents();
        if !project.iter().any(|held| held.key() == from) {
            return Ok(Following::default());
        }
        let shut = self.closed_documents().map_err(|_| UNREAD)?;
        let open = project.iter().map(|held| held.authoring());
        let mut calculations = Calculations::new();
        for held in open.chain(shut.iter().map(|(_, held)| held)) {
            calculations.extend(functions_named(held.symbols()));
        }
        let mut following = Following {
            calculations,
            ..Following::default()
        };
        let others = project.iter().filter(|held| held.key() != from);
        // Where another document declares the name too, the cells may mean that one.
        let declared = |held: &Authoring| held.declares_called(subject, old);
        if !matches!(subject, Subject::Row(_))
            && (others.clone().any(|held| declared(held.authoring()))
                || shut.iter().any(|(_, held)| declared(held)))
        {
            return Ok(following);
        }
        let renaming = Renaming {
            subject,
            old,
            new,
            calculations: &following.calculations,
        };
        for document in others {
            if let Some(plan) = following_of(document.authoring(), &renaming)? {
                following.open.push((document.key(), plan));
            }
        }
        for (path, held) in &shut {
            if following_of(held, &renaming)?.is_some() {
                following.closed.push(path.clone());
            }
        }
        if self.workspace.documents().len() + following.closed.len() > MAX_DOCUMENTS {
            return Err(TOO_MANY);
        }
        Ok(following)
    }

    /// Open the closed document at `path` without showing it.
    fn open_behind(&mut self, path: &std::path::Path) -> Result<u64, String> {
        let shown = storage::display(path);
        let loaded = storage::load(&Disk, path).map_err(|error| error.said())?;
        let name = path
            .file_stem()
            .map_or_else(|| shown.clone(), |stem| stem.to_string_lossy().into_owned());
        let binding = Binding {
            path: loaded.path.clone(),
            base: loaded.base,
        };
        let active = self.workspace.active;
        let key = self
            .workspace
            .adopt(&loaded.document, name, Some(binding))
            .map_err(|error| error.message())?;
        self.workspace.active = active;
        Ok(key)
    }

    /// Leave closed again the documents that were opened for a change that was refused.
    fn close_behind(&mut self, keys: Vec<u64>) {
        for key in keys {
            if let Err(error) = self.workspace.remove(key) {
                self.refuse(error.message());
            }
        }
    }

    /// Rename, with `rename`, the declaration `id` of the document of `from` to `name`.
    /// Where the cells of tables call it by name, those of the project follow.
    pub(in crate::studio) fn rename_called(
        &mut self,
        (from, id): (u64, SymbolId),
        name: &str,
        rename: impl FnOnce(&mut Self) -> bool,
    ) {
        let document = self.workspace.get(from);
        let called = document.and_then(|held| held.authoring().called(id));
        let called = called.map(|(subject, old)| (subject, old.to_owned()));
        match called.filter(|(_, old)| old != name) {
            Some((subject, old)) => {
                self.rename_across(from, (subject, &old, name), |studio, _| rename(studio));
            }
            None => {
                rename(self);
            }
        }
    }

    /// Rename, with `rename`, something of the document of `from` that the tables of the
    /// project call `old`, and every use of it in the other documents, as one change.
    /// `rename` is given the functions the tables name. Closed documents that use the
    /// name are opened and left to be saved. Nothing is changed unless every one of them
    /// can follow.
    pub(in crate::studio) fn rename_across(
        &mut self,
        from: u64,
        renamed: (Subject<'_>, &str, &str),
        rename: impl FnOnce(&mut Self, &Calculations) -> bool,
    ) {
        let following = match self.following(from, renamed) {
            Ok(following) => following,
            Err(why) => return self.refuse(why),
        };
        let (subject, old, new) = renamed;
        let renaming = Renaming {
            subject,
            old,
            new,
            calculations: &following.calculations,
        };
        let mut closed = Vec::new();
        let mut plans = following.open;
        for path in &following.closed {
            let planned = match self.open_behind(path) {
                Ok(key) => {
                    closed.push(key);
                    let held = self.workspace.get(key).ok_or(UNREAD);
                    held.and_then(|held| following_of(held.authoring(), &renaming))
                        .map(|plan| plan.map(|plan| (key, plan)))
                }
                Err(why) => {
                    self.build.lines.push(Line {
                        level: Level::Error,
                        text: [&storage::display(path), ": ", &why].concat(),
                        target: None,
                    });
                    Err(UNREAD)
                }
            };
            match planned {
                Ok(planned) => plans.extend(planned),
                Err(why) => {
                    self.close_behind(closed);
                    return self.refuse(why);
                }
            }
        }
        let version = |studio: &Self, key| studio.workspace.get(key).map(Document::version);
        let before = version(self, from);
        if !rename(self, &following.calculations) {
            // A refused rename leaves open only what was open before it.
            return self.close_behind(closed);
        }
        let mut members: Vec<Linked> = Vec::new();
        if let Some((before, after)) = before.zip(version(self, from)) {
            members.push(Linked {
                key: from,
                before,
                after,
            });
        }
        for (key, plan) in plans {
            let before = version(self, key);
            match self.workspace.commit(key, plan) {
                Ok(_) => {
                    if let Some((before, after)) = before.zip(version(self, key)) {
                        members.push(Linked { key, before, after });
                    }
                }
                Err(error) => self.refuse(error.message()),
            }
        }
        if members.len() > 1 {
            self.workspace.link(members);
        }
    }
}
