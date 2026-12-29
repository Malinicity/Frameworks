//! Comparing the open document with a file: the file is read away from the
//! interface and the two are shown side by side.

use super::diff::{Diff, Msg};
use super::{Action, Dialog, Purpose};
use crate::storage::{self, Disk, Loaded, StoreError};
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::PathBuf;
use visual::graph::GraphError;

impl Studio {
    /// Compare the document in front with the file it was saved to.
    pub(super) fn compare_saved(&mut self) -> Task<Message> {
        let document = self.workspace.document();
        let Some(path) = document.and_then(|held| held.path()).map(PathBuf::from) else {
            self.status = "This document has never been saved";
            return Task::none();
        };
        self.compare(self.workspace.active.document(), path)
    }

    pub(super) fn compare_with(&mut self) -> Task<Message> {
        let key = self.workspace.active.document();
        self.browse(Purpose::Compare { key })
    }

    pub(super) fn compare(&mut self, key: u64, path: PathBuf) -> Task<Message> {
        let Some(operation) = self.files.next_operation() else {
            self.status = GraphError::Exhausted.message();
            return Task::none();
        };
        self.files.comparing = Some((operation, key));
        self.status = "Reading the file…";
        let lost = Action::Compared(operation, Err(StoreError::Interrupted));
        self.background(lost, move || {
            Action::Compared(operation, storage::load(&Disk, &path))
        })
    }

    pub(super) fn finish_comparison(
        &mut self,
        operation: u64,
        read: Result<Loaded, StoreError>,
    ) -> Task<Message> {
        let wanted = self.files.comparing.take_if(|held| held.0 == operation);
        let held = wanted.and_then(|(_, key)| self.workspace.get(key));
        let Some(document) = held else {
            return Task::none();
        };
        let loaded = match read {
            Ok(loaded) => loaded,
            Err(error) => {
                self.status = error.message();
                return Task::none();
            }
        };
        if loaded.document.id != document.id() {
            self.status = "That file holds a different document, not another version of this one";
            return Task::none();
        }
        let now = match document.snapshot() {
            Ok(now) => now,
            Err(error) => {
                self.status = error.message();
                return Task::none();
            }
        };
        let place = storage::display(&loaded.path);
        let title = [document.name(), ", compared with ", &place].concat();
        let saved = document.path() == Some(loaded.path.as_path());
        let other = loaded.path.file_name().filter(|_| !saved);
        let other = other.map(|name| name.to_string_lossy().into_owned());
        match Diff::new(title, *loaded.document, now) {
            Ok(mut diff) => {
                if let Some(name) = other {
                    diff.before = name;
                }
                self.status = "Compared · nothing was changed";
                self.files.ask(Dialog::Diff(Box::new(diff)));
            }
            Err(error) => self.status = error.message(),
        }
        Task::none()
    }

    /// Move through the comparison that is open, or go where it points.
    pub(super) fn diff(&mut self, message: Msg) -> Task<Message> {
        let Some(Dialog::Diff(diff)) = &mut self.files.dialog else {
            return Task::none();
        };
        match message {
            Msg::Choose(index) => diff.choose(index),
            Msg::Previous => diff.step(true),
            Msg::Next => diff.step(false),
            Msg::Go => {
                if let Some(target) = diff.there() {
                    self.files.dialog = None;
                    return self.goto(target);
                }
            }
        }
        Task::none()
    }
}
