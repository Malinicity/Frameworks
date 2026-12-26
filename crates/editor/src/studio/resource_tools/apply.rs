//! Applying what was previewed, undoing and redoing it, and importing again. Each write has an
//! operation and a project of its own, and only its own answer settles it.

use super::{Change, Msg, NEEDS_ENGINE, STALE, Stage};
use crate::storage::resource_tools::{Batch, RECOVERY, Step, apply, settled};
use crate::studio::build::{Line, spawn};
use crate::studio::trust::{self, SAFE_MODE, Warrant};
use crate::studio::{Message, Studio};
use builder::{Level, Proposal};
use iced::Task;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const FAILED: &str = "Changing resources failed · see Output";

/// Whether the files were published, and whether the project was imported again.
type Done = (Result<(), String>, Result<(), String>);

fn primaries(proposal: &Proposal) -> Vec<(String, String)> {
    let moves = proposal.moves.iter();
    let own = moves.filter(|row| !row.from.ends_with(".import") && !row.from.ends_with(".uid"));
    own.map(|row| (["res://", &row.from].concat(), ["res://", &row.to].concat()))
        .collect()
}

pub(super) fn batch_of(proposal: &Proposal) -> Batch {
    Batch {
        files: proposal.files.clone(),
        moves: proposal.moves.clone(),
        pairs: primaries(proposal),
    }
}

/// Have the engine import a project again, when its files are settled and its author still allows
/// it to run. No warrant is the grant of one invocation, which nothing withdraws.
pub(in crate::studio) fn import(
    warrant: Option<&Warrant>,
    state: &Path,
    engine: &Path,
    project: &Path,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let _turn = crate::studio::run::importing();
    settled(state, project)?;
    trust::check(warrant)?;
    let imported = builder::import(engine, project, cancel);
    imported.map_err(|error| error.to_string())
}

/// Publish a batch and, when files moved, have the engine import the project again. The grant and
/// `still` are asked before anything and once the storage is about to write its first row.
/// `cancel` stops the engine; what was published stays, and the project is imported later.
pub(super) fn publish(
    warrant: Option<&Warrant>,
    (state, project, engine): (&Path, &Path, &Path),
    batch: &Batch,
    cancel: &AtomicBool,
    still: impl Fn() -> Result<(), String>,
) -> (Result<(), String>, Result<(), String>) {
    let admitted = || trust::check(warrant).and_then(|()| still());
    if let Err(why) = admitted() {
        return (Err(why), Ok(()));
    }
    let published = apply(state, project, batch, |step| match step {
        Step::Before(0) => admitted().map_err(io::Error::other),
        _ => Ok(()),
    });
    if published.is_err() || batch.moves.is_empty() {
        return (published, Ok(()));
    }
    (published, import(warrant, state, engine, project, cancel))
}

pub(super) fn answered(operation: u64, answer: Result<Done, &'static str>) -> Message {
    let (published, imported) = match answer {
        Ok(done) => done,
        Err(why) => (Err(why.to_owned()), Ok(())),
    };
    Message::ResourceTools(Msg::Applied(operation, published, imported))
}

impl Studio {
    /// Take the project for a write, under a new operation.
    pub(super) fn begin_write(
        &mut self,
        project: PathBuf,
        batch: Option<(Change, Direction)>,
    ) -> u64 {
        let operation = self.operation();
        self.resources.busy = true;
        // The write imports what it leaves: a look in progress would only be in its way.
        self.intake.stop();
        self.pending_batch = Some(Pending {
            operation,
            project,
            batch,
        });
        operation
    }

    pub(super) fn apply_proposal(&mut self) -> Task<Message> {
        let (Some(project), Some(state)) = (self.resource_project(), self.state_folder()) else {
            return Task::none();
        };
        let engine = crate::studio::run::project::engine(self.prefs.engine.as_deref());
        if self.resources.busy {
            return Task::none();
        }
        let warrant = self.admitted();
        let Some(form) = self.resource_form() else {
            return Task::none();
        };
        let Stage::Proposed(proposal, ticket) = form.stage.clone() else {
            return Task::none();
        };
        let chosen = (form.open, form.revision) == (ticket.open, ticket.revision);
        let current = chosen
            && self.still_admitted(&ticket)
            && self.resources.project.as_ref() == Some(&project);
        let Some(form) = self.resource_form() else {
            return Task::none();
        };
        let Ok(engine) = engine else {
            form.note = Some(NEEDS_ENGINE.to_owned());
            return Task::none();
        };
        let Some(warrant) = warrant else {
            form.stage = Stage::Idle;
            form.note = Some(SAFE_MODE.to_owned());
            return Task::none();
        };
        if !current {
            form.stage = Stage::Idle;
            form.note = Some(STALE.to_owned());
            return Task::none();
        }
        form.stage = Stage::Applying;
        let batch = batch_of(&proposal);
        let name = form.run.as_ref().map_or("Tool", |run| &run.label);
        let change = Change {
            name: name.to_owned(),
            batch: batch.clone(),
        };
        let operation = self.begin_write(project.clone(), Some((change, Direction::Forward)));
        spawn(
            move || {
                let still = || proposal.unchanged(&project);
                // The dialog has no Cancel for a write.
                let never = AtomicBool::new(false);
                publish(
                    Some(&warrant),
                    (&state, &project, &engine),
                    &batch,
                    &never,
                    still,
                )
            },
            move |answer| answered(operation, answer),
        )
    }

    pub(super) fn replay(&mut self, forward: bool) -> Task<Message> {
        let (Some(project), Some(state)) = (self.resource_project(), self.state_folder()) else {
            return Task::none();
        };
        let Some(warrant) = self.admitted() else {
            self.status = SAFE_MODE;
            return Task::none();
        };
        let Ok(engine) = crate::studio::run::project::engine(self.prefs.engine.as_deref()) else {
            self.status = NEEDS_ENGINE;
            return Task::none();
        };
        let history = &self.resources;
        if history.project.as_ref() != Some(&project) || self.build.publishing() {
            return Task::none();
        }
        let wanted = if forward {
            history.can_redo().then_some(history.at)
        } else {
            history.can_undo().then(|| history.at - 1)
        };
        let Some(change) = wanted.and_then(|at| history.done.get(at)).cloned() else {
            return Task::none();
        };
        let (run, direction) = if forward {
            (change.batch.clone(), Direction::Redo)
        } else {
            (change.batch.inverse(), Direction::Undo)
        };
        let operation = self.begin_write(project.clone(), Some((change, direction)));
        spawn(
            move || {
                let (places, never) = ((&*state, &*project, &*engine), AtomicBool::new(false));
                publish(Some(&warrant), places, &run, &never, || Ok(()))
            },
            move |answer| answered(operation, answer),
        )
    }

    pub(super) fn import_again(&mut self) -> Task<Message> {
        let (Some(project), Some(state)) = (self.resource_project(), self.state_folder()) else {
            return Task::none();
        };
        let engine = crate::studio::run::project::engine(self.prefs.engine.as_deref());
        if self.resources.busy || !self.import_pending() {
            return Task::none();
        }
        let Some(warrant) = self.admitted() else {
            self.status = SAFE_MODE;
            return Task::none();
        };
        let Ok(engine) = engine else {
            self.status = NEEDS_ENGINE;
            return Task::none();
        };
        let operation = self.begin_write(project.clone(), None);
        spawn(
            move || {
                let never = AtomicBool::new(false);
                let imported = import(Some(&warrant), &state, &engine, &project, &never);
                (Ok(()), imported)
            },
            move |answer| answered(operation, answer),
        )
    }

    /// The write `operation` stands for, when it is the one awaited.
    pub(super) fn answered_write(&mut self, operation: u64) -> Option<Pending> {
        let held = self
            .pending_batch
            .take_if(|held| held.operation == operation)?;
        self.resources.busy = false;
        Some(held)
    }

    /// Keep what came of a write in the Output, and in the dialog when it is open for the same
    /// project.
    pub(super) fn told_of(&mut self, project: &Path, told: &str, failed: bool) -> bool {
        let shown = self.resource_project().as_deref() == Some(project);
        let open = shown && self.resource_form().is_some();
        if failed || !open {
            self.build.lines.push(Line {
                level: if failed { Level::Error } else { Level::Note },
                text: ["Tool History · ", &project.to_string_lossy(), " · ", told].concat(),
                target: None,
            });
        }
        if !open {
            self.status = if failed {
                FAILED
            } else {
                "Changing resources finished"
            };
        }
        if told.contains(RECOVERY) {
            self.status = "Recovery required · see Tools > Tool History";
        }
        if let Some(form) = self.resource_form().filter(|_| open) {
            // What was applied here stays to be undone, whatever else is written from it.
            if !matches!(form.stage, Stage::Applied) {
                form.stage = Stage::Idle;
            }
            form.note = Some(told.to_owned());
        }
        open
    }

    /// What came of applying, undoing, redoing or importing again.
    pub(super) fn applied(
        &mut self,
        operation: u64,
        (published, imported): (Result<(), String>, Result<(), String>),
    ) -> Task<Message> {
        let Some(Pending { project, batch, .. }) = self.answered_write(operation) else {
            return Task::none();
        };
        let undo = matches!(batch, Some((_, Direction::Undo)));
        let told = match (&published, &imported) {
            (Ok(()), Ok(())) if undo => String::from("Undone · Tools > Tool History can redo it"),
            (Ok(()), Ok(())) if batch.is_some() => {
                String::from("Done · Undo restores what was there")
            }
            (Ok(()), Ok(())) => String::from("The project was imported again"),
            (Ok(()), Err(why)) => ["Changes saved · import failed: ", why].concat(),
            (Err(why), _) => why.clone(),
        };
        if published.is_ok() {
            let imports = batch
                .as_ref()
                .is_none_or(|(change, _)| !change.batch.moves.is_empty());
            if imports {
                self.note_import(&project, imported.is_ok());
            }
            if let Some((change, direction)) = batch
                && self.resources.project.as_ref() == Some(&project)
            {
                self.record(change, direction);
            }
        }
        let failed = published.is_err() || imported.is_err();
        // Only the dialog that asked for this Apply waits in that stage.
        let ran = self
            .resource_form()
            .is_some_and(|form| matches!(form.stage, Stage::Applying));
        let shown = self.told_of(&project, &told, failed);
        if (ran || undo)
            && shown
            && published.is_ok()
            && let Some(form) = self.resource_form()
        {
            // What was undone is no longer applied: the dialog is back to setting up a run.
            form.stage = if ran { Stage::Applied } else { Stage::Idle };
        }
        let composed = self.composed_after_write(operation, &project, &published);
        match self.resource_form() {
            Some(form) if shown => Task::batch([composed, Self::read_scenes(form.open, project)]),
            _ => composed,
        }
    }

    fn record(&mut self, change: Change, direction: Direction) {
        let history = &mut self.resources;
        match direction {
            Direction::Forward => {
                history.done.truncate(history.at);
                history.done.push(change);
                history.at = history.done.len();
            }
            Direction::Undo => history.at = history.at.saturating_sub(1),
            Direction::Redo => history.at = (history.at + 1).min(history.done.len()),
        }
    }
}

/// How a batch that is being run was reached.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Forward,
    Undo,
    Redo,
}

/// The write whose result is awaited: which one, of what project, and what it is for the history.
#[derive(Debug)]
pub struct Pending {
    pub(super) operation: u64,
    pub(super) project: PathBuf,
    pub(super) batch: Option<(Change, Direction)>,
}
