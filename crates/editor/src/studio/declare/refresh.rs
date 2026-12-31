//! Holding again, without being asked, what the open documents take of others.

use crate::storage;
use crate::studio::Studio;
use crate::studio::build::Line;
use crate::studio::build::project::Folder;
use builder::Level;
use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;
use visual::authoring::{Authoring, Loans, Retake, StructureError};
use visual::document::DocumentId;
use visual::graph::SymbolId;

/// The line that says a change of another document was refused here.
pub(in crate::studio) fn not_taken(name: &str, error: StructureError) -> Line {
    let text = [name, ": could not take again · ", error.message()];
    Line {
        level: Level::Warning,
        text: text.concat(),
        target: None,
    }
}

/// The lines that say a file holds columns that were removed where they are declared.
pub(in crate::studio) fn still_held(name: &str, columns: &[(SymbolId, String)]) -> Vec<Line> {
    let lines = columns.iter().map(|(symbol, column)| {
        let symbol = symbol.number().to_string();
        let text = [
            name,
            ": the file still holds the column ",
            column,
            ", removed where it is declared · edit_document `update_import` with symbol ",
            &symbol,
            " writes the file without it",
        ];
        Line {
            level: Level::Warning,
            text: text.concat(),
            target: None,
        }
    });
    lines.collect()
}

impl Studio {
    /// Take again, in every open document, the types, macros and tables of
    /// other documents that changed there, as steps that can be undone. Those
    /// that are not open are read from the project in `folder`. What cannot be
    /// read or taken stays as it is held, and is told.
    pub(in crate::studio) fn refresh_borrowed(&mut self, folder: Option<&Folder>) {
        let closed = self.closed_origins(folder);
        let keys: Vec<u64> = self.workspace.documents().iter().map(|d| d.key()).collect();
        for key in keys {
            let Some(document) = self.workspace.get(key) else {
                continue;
            };
            let loans = document.authoring().stale_loans(|id| {
                let mut open = self.workspace.documents().iter();
                let open = open.find(|other| other.id() == id);
                open.map(|other| other.authoring())
                    .or_else(|| closed.iter().find(|other| other.id() == id))
            });
            self.take_loans(key, loans);
        }
    }

    /// The documents an open one takes from that are not open, as the project
    /// holds them.
    fn closed_origins(&mut self, folder: Option<&Folder>) -> Vec<Authoring> {
        let open = self.workspace.documents();
        let held: BTreeSet<DocumentId> = open.iter().map(|d| d.id()).collect();
        let wanted: BTreeSet<DocumentId> = open
            .iter()
            .flat_map(|document| document.authoring().symbols().documents())
            .filter(|id| !held.contains(id))
            .collect();
        let Some(folder) = folder.filter(|_| !wanted.is_empty()) else {
            return Vec::new();
        };
        let paths: Vec<_> = open
            .iter()
            .filter_map(|document| document.path().map(std::path::Path::to_path_buf))
            .collect();
        let read = folder.closed(&paths, &AtomicBool::new(false));
        let read = read.and_then(|read| {
            let wanted = read
                .into_iter()
                .filter(|(_, data)| wanted.contains(&data.id));
            wanted
                .map(|(held, data)| {
                    Authoring::restore(&data).map_err(|error| {
                        [&storage::display(&held.path), ": ", error.message()].concat()
                    })
                })
                .collect::<Result<Vec<_>, _>>()
        });
        match read {
            Ok(read) => read,
            Err(why) => {
                let text = [
                    "What is taken of other documents was kept as it was: ",
                    &why,
                ];
                self.told(text.concat());
                Vec::new()
            }
        }
    }

    fn take_loans(&mut self, key: u64, loans: Vec<Loans>) {
        let mut taken = false;
        for loan in loans {
            let Some(document) = self.workspace.get(key) else {
                return;
            };
            let name = document.name().to_owned();
            let step = match document.authoring().retake(loan) {
                Ok(Retake::Step(plan)) => self.workspace.commit(key, *plan).map(|_| true),
                // What would remove work of the author waits to be asked for.
                Ok(Retake::Waits) => {
                    let text = [
                        &name,
                        ": a change in another document would remove uses of it here · ",
                        "update the declaration to see which",
                    ];
                    self.told(text.concat());
                    continue;
                }
                Ok(Retake::Nothing) => continue,
                Err(error) => Err(error),
            };
            match step {
                Ok(step) => taken |= step,
                Err(error) => self.build.lines.push(not_taken(&name, error)),
            }
        }
        if let Some(document) = self.workspace.get(key).filter(|_| taken) {
            let text = [
                document.name(),
                ": took again what changed in the documents it takes from · Ctrl+Z restores",
            ];
            let text = text.concat();
            self.told(text);
            self.declarations.forget_buffers();
            self.refresh_selection_keeping_symbol();
        }
    }

    fn told(&mut self, text: String) {
        self.build.lines.push(Line {
            level: Level::Warning,
            text,
            target: None,
        });
    }
}
