//! Publishing a document: one identified operation per write, from snapshot
//! to receipt. A result only ever settles the operation that produced it.

use super::{Action, After, Dialog};
use crate::storage::{self, Alias, Disk, Expect, Failed, Published, StoreError, Warning};
use crate::studio::workspace::{Binding, Version};
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::{Path, PathBuf};
use visual::graph::GraphError;

const UNVERIFIABLE: &str =
    "That file is in use and could not be told apart from an open document. Try again";

/// A publication in flight and the destination it holds until it reports.
pub(super) struct Flight {
    operation: u64,
    key: u64,
    path: PathBuf,
}

impl Flight {
    pub(super) const fn new(operation: u64, key: u64, path: PathBuf) -> Self {
        Self {
            operation,
            key,
            path,
        }
    }

    pub(super) const fn belongs_to(&self, operation: u64) -> bool {
        self.operation == operation
    }

    pub(super) const fn key(&self) -> u64 {
        self.key
    }

    /// The file being written.
    pub(super) fn path(&self) -> &Path {
        &self.path
    }
}

#[derive(Clone, Debug)]
pub struct Receipt {
    operation: u64,
    key: u64,
    version: Version,
    path: PathBuf,
    after: After,
    expect: Expect,
    result: Result<Published, Failed>,
    /// What the destination held when a conflict was found: the only content
    /// a later decision to overwrite may replace.
    observed: Option<Expect>,
}

#[cfg(test)]
impl Receipt {
    /// Report the publication as one whose read-back failed.
    pub(super) fn unconfirm(&mut self) {
        if let Ok(published) = &mut self.result {
            published.warning = Some(Warning::Unconfirmed);
        }
    }

    pub(super) fn leave_staging(&mut self) {
        if let Ok(published) = &mut self.result {
            published.warning = Some(Warning::StagingLeft);
        }
    }
}

const fn not_published(error: StoreError) -> Result<Published, Failed> {
    Err(Failed {
        error,
        staging_left: false,
    })
}

impl Studio {
    pub(in crate::studio) fn save(&mut self, key: u64, after: After) -> Task<Message> {
        if self.files.is_saving(key) {
            self.status = "A save of this document is already in progress";
            return Task::none();
        }
        // The file may already hold the unconfirmed bytes. Writing again before
        // knowing would report this editor's own content as a conflict.
        if self
            .workspace
            .get(key)
            .is_some_and(|document| document.unverified().is_some())
        {
            self.files.ask(Dialog::Unverified { key });
            self.status = "Not confirmed · the file could not be read back as written";
            return Task::none();
        }
        let bound = self.workspace.get(key).and_then(|document| {
            let path = document.binding()?.path.clone();
            Some((path, document.expected_base()?))
        });
        match bound {
            Some((path, base)) => self.publish(key, after, path, Expect::Matches(base)),
            None => {
                self.files.keep_report();
                self.browse(super::Purpose::Save { key, after })
            }
        }
    }

    /// Why `path` cannot be taken by document `key`: another open document is
    /// bound to it under some name, or that could not be ruled out.
    pub(super) fn claimed_elsewhere(&self, key: u64, path: &Path) -> Option<&'static str> {
        let mut verdict = None;
        for document in self.workspace.documents() {
            let Some(other) = document.path().filter(|_| document.key() != key) else {
                continue;
            };
            match storage::compare_files(other, path) {
                Alias::Same => return Some("That file is open in another document"),
                Alias::Unknown => verdict = Some(UNVERIFIABLE),
                Alias::Distinct => {}
            }
        }
        verdict
    }

    fn refusal(&self, key: u64, path: &Path) -> Option<&'static str> {
        if self.files.is_saving(key) {
            return Some("A save of this document is already in progress");
        }
        for flight in &self.files.saving {
            match storage::compare_files(&flight.path, path) {
                Alias::Same => return Some("Another document is being saved to that file"),
                Alias::Unknown => return Some(UNVERIFIABLE),
                Alias::Distinct => {}
            }
        }
        self.claimed_elsewhere(key, path)
    }

    pub(super) fn publish(
        &mut self,
        key: u64,
        after: After,
        path: PathBuf,
        expect: Expect,
    ) -> Task<Message> {
        self.publish_with(key, after, path, expect, false)
    }

    /// `upgrade` carries the decision to replace a schema 1 file with a newer one.
    pub(super) fn publish_with(
        &mut self,
        key: u64,
        after: After,
        path: PathBuf,
        expect: Expect,
        upgrade: bool,
    ) -> Task<Message> {
        if let Some(reason) = self.refusal(key, &path) {
            self.status = reason;
            return Task::none();
        }
        self.name_library(key, &path);
        let Some(document) = self.workspace.get(key) else {
            return Task::none();
        };
        let version = document.version();
        let data = match document.snapshot() {
            Ok(data) => data,
            Err(error) => {
                self.status = error.message();
                return Task::none();
            }
        };
        let Some(operation) = self.files.next_operation() else {
            self.status = GraphError::Exhausted.message();
            return Task::none();
        };
        self.files.saving.push(Flight {
            operation,
            key,
            path: path.clone(),
        });
        self.status = "Saving…";
        let mut receipt = Receipt {
            operation,
            key,
            version,
            path,
            after,
            expect,
            result: not_published(StoreError::Interrupted),
            observed: None,
        };
        self.background(Action::Saved(receipt.clone()), move || {
            let admitted = match expect {
                Expect::Matches(base) => {
                    storage::admit_format(&Disk, &receipt.path, base, data.schema(), upgrade)
                }
                Expect::Absent | Expect::Owned => Ok(()),
            };
            receipt.result = match admitted
                .and_then(|()| visual::document::encode(&data).map_err(StoreError::Format))
            {
                Ok(text) => storage::publish(&Disk, &receipt.path, text.as_bytes(), expect),
                Err(error) => not_published(error),
            };
            if let Err(Failed {
                error: StoreError::Changed,
                ..
            }) = receipt.result
            {
                receipt.observed = storage::observe(&Disk, &receipt.path).ok();
            }
            Action::Saved(receipt)
        })
    }

    pub(super) fn finish_save(&mut self, receipt: Receipt) -> Task<Message> {
        let saving = &mut self.files.saving;
        let Some(index) = saving
            .iter()
            .position(|flight| flight.operation == receipt.operation)
        else {
            return Task::none();
        };
        saving.swap_remove(index);
        let Receipt {
            key,
            version,
            path,
            after,
            expect,
            result,
            observed,
            ..
        } = receipt;
        match (result, observed) {
            (
                Err(Failed {
                    error: StoreError::OlderFormat,
                    ..
                }),
                _,
            ) => {
                self.files.ask(Dialog::Upgrade {
                    key,
                    after,
                    path,
                    expect,
                });
                self.status = StoreError::OlderFormat.message();
                Task::none()
            }
            (
                Ok(Published {
                    base,
                    warning: Some(Warning::Unconfirmed),
                }),
                _,
            ) => self.hold_unverified(key, version, Binding { path, base }),
            (Ok(published), _) => {
                let Some(document) = self.workspace.get_mut(key) else {
                    return Task::none();
                };
                let base = published.base;
                let noted = path.clone();
                let previous = document.path().map(Path::to_path_buf);
                document.written(&version, Binding { path, base });
                self.status = match published.warning {
                    Some(warning) => warning.message(),
                    None if document.is_dirty() => "Saved · newer edits are not saved yet",
                    None => "Saved",
                };
                // Before what follows the save, which may close the document.
                let offered = self.suggest_startup(key, previous.as_deref(), after);
                Task::batch([
                    self.note_recent(&noted),
                    self.settle_draft(key),
                    offered,
                    self.after_save(key, after),
                ])
            }
            (
                Err(Failed {
                    error: StoreError::Changed,
                    ..
                }),
                Some(observed),
            ) => {
                self.files.ask(Dialog::Conflict {
                    key,
                    after,
                    path,
                    observed,
                });
                self.status = StoreError::Changed.message();
                Task::none()
            }
            (Err(failed), _) => {
                self.files.discarded.clear();
                self.status = if failed.staging_left {
                    "Not saved · a temporary file could not be removed from the folder"
                } else {
                    failed.error.message()
                };
                self.files.ask(Dialog::Notice {
                    title: "The document was not saved",
                    message: failed.error.message(),
                    path: storage::display(&path),
                });
                Task::none()
            }
        }
    }
}
