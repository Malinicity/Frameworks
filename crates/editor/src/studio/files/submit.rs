//! Accepting the file chooser: admitting an opened document or a save target.

use super::{Action, Dialog, Purpose};
use crate::storage::{self, Alias, Disk, Expect, Loaded, StoreError};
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
        let mut existing = None;
        for document in self.workspace.documents() {
            let Some(path) = document.path() else {
                continue;
            };
            match storage::compare_files(path, &loaded.path) {
                Alias::Same => {
                    existing = Some(document.key());
                    break;
                }
                Alias::Unknown => {
                    browser.fail(StoreError::Busy.message(), None);
                    return Task::none();
                }
                Alias::Distinct => {}
            }
        }
        if let Some(key) = existing {
            self.files.dialog = None;
            self.workspace.activate(key);
            let noted = self.note_recent(&loaded.path);
            return Task::batch([noted, self.shown("That file is already open")]);
        }
        let name = match loaded.path.file_stem() {
            Some(stem) => stem.to_string_lossy().into_owned(),
            None => storage::display(&loaded.path),
        };
        let binding = Binding {
            path: loaded.path.clone(),
            base: loaded.base,
        };
        match self.workspace.adopt(&loaded.document, name, Some(binding)) {
            Ok(_key) => {
                self.files.dialog = None;
                Task::batch([
                    self.note_recent(&loaded.path),
                    self.shown("Document opened"),
                ])
            }
            Err(error) => {
                if let Some(Dialog::Browse(browser)) = &mut self.files.dialog {
                    browser.fail(error.message(), None);
                }
                Task::none()
            }
        }
    }

    fn refuse_choice(&mut self, message: &'static str) -> Task<Message> {
        if let Some(Dialog::Browse(browser)) = &mut self.files.dialog {
            browser.fail(message, None);
        }
        Task::none()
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
        let purpose = browser.purpose();
        match purpose {
            Purpose::Open => {
                let generation = browser.wait();
                let lost = Action::Loaded(generation, Err(StoreError::Interrupted));
                self.background(lost, move || {
                    Action::Loaded(generation, storage::load(&Disk, &path))
                })
            }
            Purpose::Save { key, after } => {
                let path = match storage::resolve(&path) {
                    Ok(path) => path,
                    Err(error) => return self.refuse_choice(error.message()),
                };
                if let Some(reason) = self.claimed_elsewhere(key, &path) {
                    return self.refuse_choice(reason);
                }
                let own = self
                    .workspace
                    .get(key)
                    .and_then(|document| document.binding())
                    .filter(|binding| binding.path == path)
                    .map(|binding| binding.base);
                // What the user is asked about is what may later be replaced.
                let expect = match own {
                    Some(base) => Expect::Matches(base),
                    None => match storage::observe(&Disk, &path) {
                        Ok(expect) => expect,
                        Err(error) => return self.refuse_choice(error.message()),
                    },
                };
                let replace = own.is_none() && expect != Expect::Absent;
                let outside = match &self.files.root {
                    Some(root) => !path.starts_with(root),
                    None => true,
                };
                if replace || (outside && own.is_none()) {
                    self.files.dialog = Some(Dialog::Confirm {
                        key,
                        after,
                        path,
                        expect,
                        outside,
                    });
                    return Task::none();
                }
                self.files.dialog = None;
                self.publish(key, after, path, expect)
            }
        }
    }
}
