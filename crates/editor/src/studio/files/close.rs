//! Closing documents and the application without losing work silently.

use super::Dialog;
use crate::studio::workspace::Document;
use crate::studio::{Message, Studio};
use iced::Task;

/// What continues once a document has been saved or discarded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum After {
    Stay,
    Close,
    Exit,
    SaveAll,
    /// Go on closing the project.
    Project,
}

impl Studio {
    pub(in crate::studio) fn close_document(&mut self, key: u64) -> Task<Message> {
        if self.files.is_saving(key) {
            self.status = "Wait for the save to finish before closing";
            return Task::none();
        }
        match self.workspace.get(key).map(Document::is_dirty) {
            Some(true) => {
                let shown = self.bring_forward(key, "Unsaved changes");
                self.files.dialog = Some(Dialog::Unsaved {
                    key,
                    after: After::Close,
                });
                shown
            }
            Some(false) => self.remove_document(key),
            None => Task::none(),
        }
    }

    /// Show the document a decision is about. Selection and camera are kept
    /// when it is already in front, so cancelling leaves the view untouched.
    pub(super) fn bring_forward(&mut self, key: u64, status: &'static str) -> Task<Message> {
        if self.workspace.active.document() == key {
            self.status = status;
            return Task::none();
        }
        self.workspace.activate(key);
        self.shown(status)
    }

    pub(super) fn remove_document(&mut self, key: u64) -> Task<Message> {
        // The draft is retired only once the document has actually left.
        match self.workspace.remove(key) {
            Ok(()) => Task::batch([self.drop_draft(key), self.shown("Document closed")]),
            Err(error) => {
                self.status = error.message();
                Task::none()
            }
        }
    }

    pub(super) fn discard_changes(&mut self) -> Task<Message> {
        let Some(Dialog::Unsaved { key, after }) = self.files.dialog else {
            return Task::none();
        };
        self.files.dialog = None;
        match after {
            After::Exit => {
                self.files.discarded.push(key);
                self.continue_exit()
            }
            After::Project => {
                let removed = self.remove_document(key);
                // One that did not leave is still to be decided about: the
                // chain stops with what was said of it.
                if self.workspace.get(key).is_some() {
                    self.hub.abandon_switch();
                    return removed;
                }
                Task::batch([removed, self.close_project()])
            }
            After::Close | After::Stay | After::SaveAll => self.remove_document(key),
        }
    }

    pub(super) fn after_save(&mut self, key: u64, after: After) -> Task<Message> {
        match after {
            After::Stay => Task::none(),
            After::Close => self.close_document(key),
            After::Exit => self.continue_exit(),
            After::SaveAll => self.save_all(),
            After::Project => self.close_project(),
        }
    }

    pub(super) fn save_all(&mut self) -> Task<Message> {
        if let Some(set) = self.save_set(|_| true) {
            return set;
        }
        let next = self
            .workspace
            .documents()
            .iter()
            .find(|document| document.is_dirty())
            .map(Document::key);
        match next {
            Some(key) => {
                let shown = self.bring_forward(key, "Saving modified documents");
                Task::batch([shown, self.save(key, After::SaveAll)])
            }
            None => {
                self.status = "All documents are saved";
                Task::none()
            }
        }
    }

    pub(super) fn request_exit(&mut self) -> Task<Message> {
        // Ending the process would leave a project half written.
        if self.hub.publishing() {
            self.status = crate::studio::welcome::PUBLISHING;
            return Task::none();
        }
        // Ending the process would drop the report that waits to be written.
        if matches!(self.files.dialog, Some(Dialog::Report(_))) {
            self.status = "Retry the migration report, or continue without it, before exiting";
            return Task::none();
        }
        match &self.files.dialog {
            // An exit is already waiting for a decision.
            Some(
                Dialog::Unsaved {
                    after: After::Exit, ..
                }
                | Dialog::Conflict {
                    after: After::Exit, ..
                }
                | Dialog::Confirm {
                    after: After::Exit, ..
                },
            ) => Task::none(),
            _ => {
                self.files.dialog = None;
                self.files.discarded.clear();
                self.continue_exit()
            }
        }
    }

    /// Continue an exit that was waiting for a draft write to land.
    pub(super) fn resume_exit(&mut self) -> Task<Message> {
        if self.files.exiting && !self.files.drafts.is_busy() {
            self.files.exiting = false;
            return self.continue_exit();
        }
        Task::none()
    }

    fn continue_exit(&mut self) -> Task<Message> {
        let pending = self
            .workspace
            .documents()
            .iter()
            .find(|document| document.is_dirty() && !self.files.discarded.contains(&document.key()))
            .map(Document::key);
        match pending {
            Some(key) if self.files.is_saving(key) => {
                self.status = "Wait for the save to finish before exiting";
                Task::none()
            }
            Some(key) => {
                let shown = self.bring_forward(key, "Unsaved changes · choose before exiting");
                self.files.dialog = Some(Dialog::Unsaved {
                    key,
                    after: After::Exit,
                });
                shown
            }
            None if !self.files.saving.is_empty() => {
                self.status = "Wait for the save to finish before exiting";
                Task::none()
            }
            None if self.files.drafts.is_busy() => {
                // A worker could otherwise recreate a draft after it is removed.
                self.files.exiting = true;
                self.status = "Finishing recovery data before exiting";
                Task::none()
            }
            None => {
                self.drop_drafts_for_exit();
                iced::exit()
            }
        }
    }
}
