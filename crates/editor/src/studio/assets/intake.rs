//! Files that arrived in the project while the editor was not looking. The
//! engine imports them when the window is looked at again and when the Scene
//! panel opens, as the editor of Godot scans when it is given the focus.

use super::Msg;
use crate::studio::build::{Line, spawn};
use crate::studio::resource_tools::compose::{Listing, read_files};
use crate::studio::resource_tools::import_project;
use crate::studio::run::project::engine;
use crate::studio::trust::Warrant;
use crate::studio::{Message, Studio};
use builder::Level;
use iced::Task;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(test)]
mod tests;

const IMPORTED: &str = "The new files of the project were imported";
const FAILED: &str = "The new files of the project could not be imported · see Output";

pub(in crate::studio) type Answer = Result<Look, Refused>;

/// The engine asked to import and what the files were then.
type Mark = (PathBuf, u64);

/// What a look found.
#[derive(Clone, Debug)]
pub struct Look {
    /// Whether this look imported.
    imported: bool,
    /// The files as they are now: one may have been deleted with nothing to import.
    files: Arc<Listing>,
}

#[derive(Clone, Debug)]
pub struct Refused {
    why: String,
    /// Set when it was the engine's import that failed.
    mark: Option<Mark>,
}

impl From<String> for Refused {
    fn from(why: String) -> Self {
        Self { why, mark: None }
    }
}

/// The one look taken at a time.
#[derive(Default)]
pub(in crate::studio) struct Intake {
    /// Set to stop the engine of the look in progress.
    looking: Option<Arc<AtomicBool>>,
    /// Another look was asked for meanwhile.
    again: bool,
    /// An import that failed: not asked for again until its engine or files change.
    failed: Option<Mark>,
}

impl Intake {
    /// Stop what is being done for a project that is no longer the one in use,
    /// or that may not be worked on now.
    pub(in crate::studio) fn stop(&mut self) {
        if let Some(cancel) = &self.looking {
            cancel.store(true, Ordering::Release);
        }
        self.again = false;
        self.failed = None;
    }
}

/// Import what the project holds and the engine has not imported, and list what
/// the project holds now.
fn import_arrived(
    warrant: Option<&Warrant>,
    (state, engine, project): (&Path, &Path, &Path),
    failed: Option<&Mark>,
    cancel: &AtomicBool,
) -> Answer {
    let unread = |error: io::Error| Refused::from(error.to_string());
    let mut imported = false;
    if builder::import_due(project, cancel).map_err(unread)? {
        let files = builder::import_mark(project, cancel).map_err(unread)?;
        let mark = (engine.to_path_buf(), files);
        if failed != Some(&mark) {
            let done = import_project(warrant, state, engine, project, cancel);
            done.map_err(|why| Refused {
                why,
                mark: Some(mark.clone()),
            })?;
            imported = true;
        }
    }
    let files = Arc::new(read_files(project)?);
    Ok(Look { imported, files })
}

impl Studio {
    /// The window is looked at again: what changed outside it is read.
    pub(in crate::studio) fn regained(&mut self) -> Task<Message> {
        self.read_modules();
        Task::batch([self.take_in(), self.look_outside()])
    }

    /// Import what the project holds and the engine has not imported, when it
    /// may run and nothing else is at work on it.
    pub(in crate::studio) fn take_in(&mut self) -> Task<Message> {
        if self.intake.looking.is_some() {
            self.intake.again = true;
            return Task::none();
        }
        if self.composition_blocked().is_some() || self.run.active() || self.build.building() {
            return Task::none();
        }
        let engine = engine(self.prefs.engine.as_deref()).ok();
        let held = self.project_folder().zip(self.state_folder()).zip(engine);
        let Some(((folder, state), engine)) = held else {
            return Task::none();
        };
        let project = folder.path().to_path_buf();
        let (warrant, failed) = (self.warrant(), self.intake.failed.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        self.intake.looking = Some(Arc::clone(&cancel));
        let root = project.clone();
        spawn(
            move || {
                let places = (state.as_path(), engine.as_path(), root.as_path());
                import_arrived(warrant.as_ref(), places, failed.as_ref(), &cancel)
            },
            move |answer| {
                let answer = match answer {
                    Ok(answer) => answer,
                    Err(lost) => Err(Refused::from(lost.to_owned())),
                };
                Message::Assets(Msg::Arrived(project, answer))
            },
        )
    }

    pub(super) fn arrived(&mut self, project: &Path, answer: Answer) -> Task<Message> {
        let look = self.intake.looking.take();
        let stopped = look.is_some_and(|cancel| cancel.load(Ordering::Acquire));
        let held = self.project_folder();
        if !stopped && held.is_some_and(|held| held.path() == project) {
            self.told_arrived(project, answer);
        }
        if std::mem::take(&mut self.intake.again) {
            return self.take_in();
        }
        Task::none()
    }

    fn told_arrived(&mut self, project: &Path, answer: Answer) {
        match answer {
            Ok(Look { imported, files }) => {
                if imported {
                    self.intake.failed = None;
                    self.note_import(project, true);
                    self.status = IMPORTED;
                }
                self.files_arrived(project, &files);
            }
            Err(Refused { why, mark }) => {
                self.intake.failed = mark;
                self.build.lines.push(Line {
                    level: Level::Error,
                    text: ["Import · ", &why].concat(),
                    target: None,
                });
                self.status = FAILED;
            }
        }
    }
}
