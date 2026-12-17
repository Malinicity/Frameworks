//! Accepting the file chooser: admitting an opened document or a save target.

use super::{Action, Dialog, Purpose};
use crate::storage::{self, Disk, Expect, Loaded, StoreError};
use crate::studio::workspace::Binding;
use crate::studio::{Message, Studio};
use iced::Task;

impl Studio {
    pub(super) fn finish_open(
        &mut self,
        generation: u64,
        result: Result<Loaded, StoreError>,
    ) -> Task<Message> {
        // A result for a dialog that was cancelled or replaced is stale.
        let Some(Dialog::Browse(browser)) = &mut self.files.dialog else {
            return Task::none();
        };
        if !browser.awaits(generation) {
            return Task::none();
        }
        let loaded = match result {
            Ok(loaded) => loaded,
            Err(error) => {
                browser.fail(error.message(), error.line());
                return Task::none();
            }
        };
        let existing = self
            .workspace
            .documents()
            .iter()
            .find(|document| document.path() == Some(loaded.path.as_path()))
            .map(|document| document.key());
        if let Some(key) = existing {
            self.files.dialog = None;
            self.workspace.activate(key);
            return self.shown("That file is already open");
        }
        let name = match loaded.path.file_stem() {
            Some(stem) => stem.to_string_lossy().into_owned(),
            None => storage::display(&loaded.path),
        };
        let binding = Binding {
            path: loaded.path,
            base: loaded.base,
        };
        match self.workspace.adopt(&loaded.document, name, Some(binding)) {
            Ok(_key) => {
                self.files.dialog = None;
                self.shown("Document opened")
            }
            Err(error) => {
                browser.fail(error.message(), None);
                Task::none()
            }
        }
    }

    pub(super) fn submit_dialog(&mut self) -> Task<Message> {
        let Some(Dialog::Browse(browser)) = &mut self.files.dialog else {
            return Task::none();
        };
        if browser.busy() {
            return Task::none();
        }
        let path = match browser.target() {
            Ok(path) => path,
            Err(error) => {
                browser.fail(error.message(), None);
                return Task::none();
            }
        };
        if let Some(parent) = path.parent() {
            self.files.folder = parent.to_path_buf();
        }
        match browser.purpose() {
            Purpose::Open => {
                let generation = browser.wait();
                self.background(move || Action::Loaded(generation, storage::load(&Disk, &path)))
            }
            Purpose::Save { key, after } => {
                let path = match storage::resolve(&path) {
                    Ok(path) => path,
                    Err(error) => {
                        browser.fail(error.message(), None);
                        return Task::none();
                    }
                };
                let claimed = self.workspace.documents().iter().any(|document| {
                    document.key() != key && document.path() == Some(path.as_path())
                });
                if claimed {
                    browser.fail("That file is open in another document.", None);
                    return Task::none();
                }
                let own = self
                    .workspace
                    .get(key)
                    .and_then(|document| document.binding())
                    .filter(|binding| binding.path == path)
                    .map(|binding| binding.base);
                let replace = own.is_none() && path.exists();
                let outside = match &self.files.root {
                    Some(root) => !path.starts_with(root),
                    None => true,
                };
                if replace || (outside && own.is_none()) {
                    self.files.dialog = Some(Dialog::Confirm {
                        key,
                        after,
                        path,
                        replace,
                        outside,
                    });
                    return Task::none();
                }
                self.files.dialog = None;
                self.publish(
                    key,
                    after,
                    path,
                    own.map_or(Expect::Absent, Expect::Matches),
                )
            }
        }
    }
}
