//! Applying what was previewed, undoing and redoing it, and taking away what earlier versions
//! left in the project.

use super::{Msg, NEEDS_ENGINE, STALE, Stage, assets};
use crate::storage::resource_tools::{Batch, RECOVERY, apply};
use crate::studio::build::spawn;
use crate::studio::{Message, Studio};
use builder::Proposal;
use iced::Task;
use std::path::Path;
use std::sync::atomic::AtomicBool;

fn primaries(proposal: &Proposal) -> Vec<(String, String)> {
    let moves = proposal.moves.iter();
    let own = moves.filter(|row| !row.from.ends_with(".import") && !row.from.ends_with(".uid"));
    own.map(|row| (["res://", &row.from].concat(), ["res://", &row.to].concat()))
        .collect()
}

fn batch_of(proposal: &Proposal) -> Batch {
    Batch {
        files: proposal.files.clone(),
        moves: proposal.moves.clone(),
        pairs: primaries(proposal),
    }
}

/// Publish a batch and, when files moved, have the engine import the project again.
pub(super) fn publish(
    (state, project, engine): (&Path, &Path, &Path),
    batch: &Batch,
) -> (Result<(), String>, Result<(), String>) {
    let published = apply(state, project, batch, |_| Ok(()));
    if published.is_err() || batch.moves.is_empty() {
        return (published, Ok(()));
    }
    let imported = builder::import(engine, project, &AtomicBool::new(false));
    (published, imported.map_err(|error| error.to_string()))
}

impl Studio {
    pub(super) fn apply_proposal(&mut self) -> Task<Message> {
        let (Some(folder), Some(state)) = (self.project_folder(), self.state_folder()) else {
            return Task::none();
        };
        let engine = crate::studio::run::project::engine(self.prefs.engine.as_deref());
        let current = match self.build.product.as_ref().map(|product| &product.tools) {
            Some(crate::studio::build::tools::Kit::Built(generation, _)) => generation.number(),
            _ => 0,
        };
        if self.resources.busy {
            return Task::none();
        }
        let Some(form) = self.resource_form() else {
            return Task::none();
        };
        let Stage::Proposed(proposal, number) = form.stage.clone() else {
            return Task::none();
        };
        let Ok(engine) = engine else {
            form.note = Some(NEEDS_ENGINE.to_owned());
            return Task::none();
        };
        if number != current {
            form.stage = Stage::Idle;
            form.note = Some(STALE.to_owned());
            return Task::none();
        }
        form.stage = Stage::Applying;
        let token = form.token;
        self.resources.busy = true;
        let (batch, project) = (batch_of(&proposal), folder.path().to_path_buf());
        self.pending_batch = Some(Pending {
            batch: batch.clone(),
            direction: Direction::Forward,
        });
        spawn(
            move || publish((&state, &project, &engine), &batch),
            move |answer| match answer {
                Ok((published, imported)) => {
                    Message::ResourceTools(Msg::Applied(token, published, imported))
                }
                Err(why) => {
                    Message::ResourceTools(Msg::Applied(token, Err(why.to_owned()), Ok(())))
                }
            },
        )
    }

    /// What came of applying, undoing or redoing: the files, and the import after a move.
    pub(super) fn applied(
        &mut self,
        _token: u64,
        (published, imported): (Result<(), String>, Result<(), String>),
    ) -> Task<Message> {
        self.resources.busy = false;
        let pending = std::mem::take(&mut self.pending_batch);
        let told = match (&published, &imported, &pending) {
            (Ok(()), Ok(()), Some(_)) => String::from("Done · Undo restores what was there"),
            (Ok(()), Err(why), Some(_)) => ["Changes saved · import failed: ", why].concat(),
            (Err(why), _, _) => why.clone(),
            (Ok(()), _, None) => String::from("Done"),
        };
        if published.is_ok() {
            if let Some(Pending { batch, direction }) = pending {
                self.record(batch, direction);
            }
        } else if told.contains(RECOVERY) {
            self.status = "Recovery required · see Tools > Resource Tools";
        }
        let reread = self
            .project_folder()
            .map(|folder| folder.path().to_path_buf());
        let Some(form) = self.resource_form() else {
            self.status = "Resource tools finished";
            return Task::none();
        };
        form.stage = Stage::Idle;
        form.note = Some(told);
        let Some(root) = reread else {
            return Task::none();
        };
        let token = form.token;
        spawn(
            move || assets::read(&root, None),
            move |answer| {
                let found = answer.map_err(str::to_owned).and_then(|found| found);
                Message::ResourceTools(Msg::Read(token, found))
            },
        )
    }

    pub(super) fn remove_legacy(&mut self) -> Task<Message> {
        let (Some(folder), Some(state)) = (self.project_folder(), self.state_folder()) else {
            return Task::none();
        };
        if self.resources.busy {
            return Task::none();
        }
        let Some(form) = self.resource_form() else {
            return Task::none();
        };
        let token = form.token;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let backup = state.join("legacy-backup").join(stamp.to_string());
        let project = folder.path().to_path_buf();
        self.resources.busy = true;
        spawn(
            move || builder::remove(&project, &backup),
            move |answer| {
                let done = answer.map_err(str::to_owned).and_then(|done| done);
                Message::ResourceTools(Msg::Removed(token, done))
            },
        )
    }

    pub(super) fn removed(
        &mut self,
        token: u64,
        done: Result<Vec<String>, String>,
    ) -> Task<Message> {
        self.resources.busy = false;
        let root = self
            .project_folder()
            .map(|folder| folder.path().to_path_buf());
        let Some(form) = self.resource_form().filter(|form| form.token == token) else {
            return Task::none();
        };
        match done {
            Ok(lines) => {
                form.note = Some(lines.join(" · ")).filter(|text| !text.is_empty());
                form.legacy = root
                    .and_then(|root| builder::find(&root).ok())
                    .filter(|found| !found.is_empty());
            }
            Err(why) => form.note = Some(why),
        }
        Task::none()
    }

    pub(super) fn record(&mut self, batch: Batch, direction: Direction) {
        let history = &mut self.resources;
        match direction {
            Direction::Forward => {
                history.done.truncate(history.at);
                history.done.push(batch);
                history.at = history.done.len();
            }
            Direction::Undo => history.at = history.at.saturating_sub(1),
            Direction::Redo => history.at = (history.at + 1).min(history.done.len()),
        }
    }

    pub(super) fn replay(&mut self, forward: bool) -> Task<Message> {
        let (Some(folder), Some(state)) = (self.project_folder(), self.state_folder()) else {
            return Task::none();
        };
        let Ok(engine) = crate::studio::run::project::engine(self.prefs.engine.as_deref()) else {
            self.status = NEEDS_ENGINE;
            return Task::none();
        };
        let history = &mut self.resources;
        let wanted = if forward {
            history.can_redo().then_some(history.at)
        } else {
            history.can_undo().then(|| history.at - 1)
        };
        let Some(batch) = wanted.and_then(|at| history.done.get(at)).cloned() else {
            return Task::none();
        };
        history.busy = true;
        let run = if forward {
            batch.clone()
        } else {
            batch.inverse()
        };
        let direction = if forward {
            Direction::Redo
        } else {
            Direction::Undo
        };
        self.pending_batch = Some(Pending { batch, direction });
        let token = self.resource_form().map_or(0, |form| form.token);
        let project = folder.path().to_path_buf();
        spawn(
            move || publish((&state, &project, &engine), &run),
            move |answer| match answer {
                Ok((published, imported)) => {
                    Message::ResourceTools(Msg::Applied(token, published, imported))
                }
                Err(why) => {
                    Message::ResourceTools(Msg::Applied(token, Err(why.to_owned()), Ok(())))
                }
            },
        )
    }
}

/// How a batch that is being run was reached.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Forward,
    Undo,
    Redo,
}

/// The batch whose result is awaited, and what it is for the history.
#[derive(Debug)]
pub struct Pending {
    batch: Batch,
    direction: Direction,
}
