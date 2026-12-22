//! Leaving a game project, and what was cut in one.

use super::{After, Dialog, Unfinished};
use crate::studio::build::Line;
use crate::studio::build::project::Folder;
use crate::studio::settings::HELD;
use crate::studio::welcome::{Interrupted, PUBLISHING};
use crate::studio::workspace::Document;
use crate::studio::{Message, Studio};
use builder::Level;
use iced::Task;
use std::path::Path;

impl Studio {
    /// Why the interrupted work of the project at `root` is not recovered now:
    /// what it writes over is open or being written.
    pub(in crate::studio) fn unrecoverable(
        &self,
        root: &Path,
        left: Interrupted,
    ) -> Option<&'static str> {
        const SAVING: &str = "Wait for the save to finish before recovering";
        match left {
            // Which files the saves hold is not known without reading them.
            Interrupted::Saves => (!self.files.saving.is_empty()).then_some(SAVING),
            Interrupted::Files => {
                let folder = Folder::of(root)?;
                let mut writes = self.files.saving.iter();
                let mut open = self.workspace.documents().iter();
                let active = self.project_folder();
                let running = active.is_some_and(|held| folder.is_at(held.path()))
                    && (self.build.building() || self.run.active());
                if writes.any(|flight| folder.holds(flight.path())) {
                    Some(SAVING)
                } else if open.any(|held| held.path().is_some_and(|path| folder.holds(path))) {
                    Some("Close the documents of this project before recovering it")
                } else if running {
                    Some("Stop the game and the build before recovering the project")
                } else {
                    self.resources.busy().then_some(HELD)
                }
            }
        }
    }

    /// Say why nothing may write in a project, when that is so.
    pub(in crate::studio) fn project_settled(&mut self, why: Option<String>) {
        let Some(text) = why else {
            return;
        };
        self.status = "Recovery required · see Output";
        self.build.lines.push(Line {
            level: Level::Error,
            text,
            target: None,
        });
    }

    /// Why the project stays open: work that reads or writes it is not over.
    fn held_open(&self, folder: &Folder) -> Option<&'static str> {
        let mut writes = self.files.saving.iter();
        if writes.any(|flight| folder.holds(flight.path())) {
            Some("Wait for the save to finish before closing")
        } else if self.build.building() {
            Some("Wait for the build to finish before closing the project")
        } else if self.run.active() {
            Some("Stop the game before closing the project")
        } else if self.resources.busy() {
            Some(HELD)
        } else if self.authoring.holds_builds() {
            Some("Wait for the environment to be set up before closing the project")
        } else if self.unfinished_saves() == Unfinished::Recovering {
            Some("Wait for the recovery to finish before closing the project")
        } else if self.hub.publishing() {
            // A retry of the migration report may ask again once it is over.
            Some(PUBLISHING)
        } else {
            None
        }
    }

    /// Close the documents of the project, asking about the unsaved ones, and
    /// then stop building and running in it.
    pub(in crate::studio) fn close_project(&mut self) -> Task<Message> {
        let Some(folder) = self.project_folder() else {
            self.status = "No project is open";
            return Task::none();
        };
        if let Some(why) = self.held_open(&folder) {
            self.status = why;
            return Task::none();
        }
        // The report of the project is only retried while the project is here.
        if self.files.report_waits(Some(folder.path())) {
            self.status = "Retry the migration report, or continue without it, before closing";
            return Task::none();
        }
        let mut closing = Vec::new();
        loop {
            let mut open = self.workspace.documents().iter();
            let held = open.find(|held| held.path().is_some_and(|path| folder.holds(path)));
            let Some((key, dirty)) = held.map(|held| (held.key(), Document::is_dirty(held))) else {
                break;
            };
            if self.files.is_saving(key) {
                self.status = "Wait for the save to finish before closing";
                return Task::batch(closing);
            }
            if dirty {
                closing.push(self.bring_forward(key, "Unsaved changes"));
                let after = After::Project;
                self.files.ask(Dialog::Unsaved { key, after });
                return Task::batch(closing);
            }
            closing.push(self.remove_document(key));
            if self.workspace.get(key).is_some() {
                return Task::batch(closing);
            }
        }
        let unkept = self.choose_project(None);
        self.status = "Project closed";
        if let Some(why) = unkept {
            self.status = why;
        }
        closing.push(self.project_closed());
        Task::batch(closing)
    }
}
