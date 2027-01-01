//! Accepting the file chooser: admitting an opened document or a save target.

mod template;

use super::browse::engine_project;
use super::{Action, Dialog, Purpose};
use crate::storage::{self, Disk, Expect, Loaded, StoreError};
use crate::studio::welcome::{self, Request};
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::Path;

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
                browser.refuse(error);
                return Task::none();
            }
        };
        if browser.purpose() == Purpose::InsertTemplate {
            self.insert_template(&loaded.document);
            return Task::none();
        }
        match self.integrate(&loaded, None) {
            Ok(opened) => {
                self.files.dialog = None;
                opened
            }
            Err(why) => {
                if let Some(Dialog::Browse(browser)) = &mut self.files.dialog {
                    browser.fail(why, None);
                }
                Task::none()
            }
        }
    }

    /// The spreadsheet that was chosen for a table is read, or why not.
    pub(super) fn finish_rows(&mut self, generation: u64, read: Result<String, &'static str>) {
        let Some(Dialog::Browse(browser)) = &mut self.files.dialog else {
            return;
        };
        let Purpose::Rows { key, table } = browser.purpose() else {
            return;
        };
        if browser.awaits(generation) {
            match read {
                Ok(text) => self.show_sheet(key, table, &text),
                Err(why) => browser.fail(why, None),
            }
        }
    }

    fn refuse_choice(&mut self, message: &'static str) -> Task<Message> {
        if let Some(Dialog::Browse(browser)) = &mut self.files.dialog {
            browser.fail(message, None);
        }
        Task::none()
    }

    /// The chooser is done: the hub takes what was chosen in it.
    fn ask_hub(&mut self, request: Request) -> Task<Message> {
        self.files.dialog = None;
        self.hub_message(welcome::Msg::Ask(request))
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
        let purpose = browser.purpose();
        if purpose == Purpose::SaveTemplate {
            // A publication is allowed to the resolved path only.
            return match storage::resolve(&path) {
                Ok(path) => self.save_template(&path),
                Err(error) => self.refuse_choice(error.message()),
            };
        }
        if purpose != Purpose::InsertTemplate
            && let Some(parent) = path.parent()
        {
            self.files.folder = parent.to_path_buf();
        }
        match purpose {
            Purpose::SaveTemplate => Task::none(),
            // The engine project file stands for its folder, which the hub
            // opens, upgrades or repairs.
            Purpose::Manifest if engine_project(&path) => match path.parent() {
                Some(folder) => self.ask_hub(Request::OpenFolder(folder.to_path_buf())),
                None => self.refuse_choice(StoreError::InvalidPath.message()),
            },
            Purpose::Manifest | Purpose::Locate => {
                let replacing = browser.replacing().map(Path::to_path_buf);
                self.ask_hub(Request::OpenManifest { path, replacing })
            }
            Purpose::Folder => self.ask_hub(Request::OpenFolder(path)),
            Purpose::Import => self.ask_hub(Request::ImportFolder(path)),
            Purpose::ImportFile => {
                self.import_chosen(&path);
                Task::none()
            }
            Purpose::Parent => {
                self.files.dialog = None;
                self.hub.choose_parent(path);
                Task::none()
            }
            Purpose::Content { key } => {
                self.files.dialog = None;
                self.write_content(key, &path);
                Task::none()
            }
            Purpose::Profile => {
                self.files.dialog = None;
                self.write_profile(&path);
                Task::none()
            }
            Purpose::Copy { .. } | Purpose::Source { .. } | Purpose::Report => {
                self.deliver_copy(purpose, &path);
                Task::none()
            }
            Purpose::Open | Purpose::InsertTemplate => {
                let generation = browser.wait();
                let lost = Action::Loaded(generation, Err(StoreError::Interrupted));
                self.background(lost, move || {
                    Action::Loaded(generation, storage::load(&Disk, &path))
                })
            }
            Purpose::Compare { key } => {
                self.files.dialog = None;
                self.compare(key, path)
            }
            Purpose::Rows { .. } => {
                let generation = browser.wait();
                let lost = Action::Rows(generation, Err(StoreError::Interrupted.message()));
                self.background(lost, move || {
                    Action::Rows(generation, crate::studio::contents::read(&path))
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
                // The open project, else the folder the editor was started in.
                let project = self
                    .project_folder()
                    .and_then(|folder| storage::resolve(folder.path()).ok());
                let outside = project
                    .or_else(|| self.files.root.clone())
                    .is_none_or(|root| !path.starts_with(root));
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
