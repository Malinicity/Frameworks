//! Consent to run what a project of the user holds. Opening, reading and
//! searching run nothing. Building into it, running it and asking the engine
//! for its scripts do, so the author is asked once for each place a project
//! is at, and again when it moves.

use super::files::Dialog;
use super::{Message, Studio};
use iced::Task;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

/// More projects than this are not remembered; the oldest is asked again.
const REMEMBERED: usize = 64;

/// What waits for the answer.
#[derive(Clone, Debug)]
pub struct Question {
    pub(super) project: PathBuf,
    then: Message,
    /// What is done instead when the answer is no.
    otherwise: Option<Message>,
}

impl Question {
    pub(super) const fn has_other_way(&self) -> bool {
        self.otherwise.is_some()
    }
}

/// Whether the author allowed the project in `folder` to run.
pub(crate) fn may_run(folder: &Path) -> bool {
    let Some(folder) = super::build::project::Folder::of(folder) else {
        return false;
    };
    let file = crate::storage::preferences::file();
    let held = file.map(|file| crate::storage::preferences::read(&file));
    held.is_some_and(|held| held.trusted.iter().any(|place| folder.is_at(place)))
}

impl Studio {
    /// The project in use, when its author has not allowed it to run.
    pub(super) fn stranger(&self) -> Option<PathBuf> {
        let folder = self.project_folder()?;
        let trusted = self.prefs.trusted.iter();
        let known = trusted.clone().any(|held| folder.is_at(held));
        (!known).then(|| folder.path().to_path_buf())
    }

    /// Ask before `then` runs code of `project`.
    pub(super) fn ask_trust(
        &mut self,
        project: PathBuf,
        then: Message,
        otherwise: Option<Message>,
    ) -> Task<Message> {
        self.status = "This project has not been allowed to run";
        self.files.ask(Dialog::Trust(Box::new(Question {
            project,
            then,
            otherwise,
        })));
        Task::none()
    }

    pub(super) fn trust(&mut self, question: Question) -> Task<Message> {
        self.remember_trust(&question.project);
        self.update(question.then)
    }

    pub(super) fn decline_trust(&mut self) -> Task<Message> {
        let Some(Dialog::Trust(question)) = self.files.dialog.take() else {
            return Task::none();
        };
        match question.otherwise {
            Some(other) => self.update(other),
            None => Task::none(),
        }
    }

    pub(super) fn remember_trust(&mut self, project: &Path) {
        let trusted = &mut self.prefs.trusted;
        if trusted.len() >= REMEMBERED {
            trusted.remove(0);
        }
        trusted.push(project.to_path_buf());
        self.store_preferences();
    }

    /// The project in use may run, as if its author had been asked.
    #[cfg(test)]
    pub(super) fn allow_project(&mut self) {
        if let Some(project) = self.stranger() {
            self.remember_trust(&project);
        }
    }

    /// Keep the choices for the next start. A failure loses only them.
    pub(super) fn store_preferences(&mut self) {
        if let Some(file) = &self.preferences
            && let Err(error) = crate::storage::preferences::write(file, &self.prefs)
        {
            self.status = error.message();
        }
    }
}
