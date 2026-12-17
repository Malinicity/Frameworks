//! Revert to Saved. The file is read and admitted like any opened document;
//! the open document and its draft stay untouched until a candidate that the
//! user approved has been read again and found unchanged.

use super::{Action, Dialog};
use crate::storage::{self, Base, Disk, Loaded, StoreError};
use crate::studio::workspace::{Binding, Version};
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Request {
    operation: u64,
    key: u64,
    /// The document state the decision is about.
    version: Version,
    path: PathBuf,
    /// Content the user has already approved loading.
    approved: Option<Base>,
    result: Result<Loaded, StoreError>,
}

/// A revert waiting for the user's decision.
#[derive(Clone, Debug)]
pub struct Question {
    key: u64,
    path: PathBuf,
    candidate: Base,
    /// The file no longer holds what this document was opened from or saved as.
    external: bool,
}

impl Question {
    pub const fn key(&self) -> u64 {
        self.key
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub const fn external(&self) -> bool {
        self.external
    }
}

impl Studio {
    pub(super) fn request_revert(&mut self) -> Task<Message> {
        let key = self.workspace.active.document();
        self.read_for_revert(key, None)
    }

    pub(super) fn confirm_revert(&mut self, question: &Question) -> Task<Message> {
        self.read_for_revert(question.key, Some(question.candidate))
    }

    fn read_for_revert(&mut self, key: u64, approved: Option<Base>) -> Task<Message> {
        if self.files.is_saving(key) {
            self.status = "Wait for the save to finish before reverting";
            return Task::none();
        }
        let Some(document) = self.workspace.get(key) else {
            return Task::none();
        };
        let Some(path) = document.path().map(PathBuf::from) else {
            self.status = "This document has never been saved, so there is nothing to revert to";
            return Task::none();
        };
        let version = document.version();
        let Some(operation) = self.files.next_operation() else {
            self.status = visual::graph::GraphError::Exhausted.message();
            return Task::none();
        };
        self.files.reverting = Some(operation);
        self.status = "Reading the saved file…";
        let mut request = Request {
            operation,
            key,
            version,
            path,
            approved,
            result: Err(StoreError::Interrupted),
        };
        self.background(Action::Reverted(request.clone()), move || {
            request.result = storage::load(&Disk, &request.path);
            Action::Reverted(request)
        })
    }

    pub(super) fn finish_revert(&mut self, request: Request) -> Task<Message> {
        if self.files.reverting != Some(request.operation) {
            return Task::none();
        }
        self.files.reverting = None;
        let Some(document) = self.workspace.get(request.key) else {
            return Task::none();
        };
        let bound = document.binding().map(|binding| binding.base);
        if self.files.dialog.is_some()
            || self.files.is_saving(request.key)
            || !document.is_at(&request.version)
        {
            self.status = "The document changed, so it was not reverted";
            return Task::none();
        }
        let loaded = match request.result {
            Ok(loaded) => loaded,
            Err(error) => return self.refuse_revert(error.message(), &request.path),
        };
        if loaded.document.id != document.id() {
            return self.refuse_revert(
                "That file now holds a different document. Open it instead.",
                &request.path,
            );
        }
        if request.approved != Some(loaded.base) {
            self.status = "Revert to saved";
            self.files.dialog = Some(Dialog::Revert(Question {
                key: request.key,
                external: bound != Some(loaded.base),
                candidate: loaded.base,
                path: request.path,
            }));
            return Task::none();
        }
        let binding = Binding {
            path: request.path,
            base: loaded.base,
        };
        match self
            .workspace
            .replace(request.key, &loaded.document, binding)
        {
            Ok(()) => Task::batch([
                self.drop_draft(request.key),
                self.shown("Reverted to the saved file · undo history starts here"),
            ]),
            Err(error) => {
                self.status = error.message();
                Task::none()
            }
        }
    }

    fn refuse_revert(&mut self, message: &'static str, path: &std::path::Path) -> Task<Message> {
        self.status = message;
        self.files.dialog = Some(Dialog::Notice {
            title: "The document was not reverted",
            message,
            path: storage::display(path),
        });
        Task::none()
    }
}
