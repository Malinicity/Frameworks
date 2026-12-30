//! Reading the scenes, previewing the staged edits and applying what was previewed. The engine
//! runs off the thread of the interface, can be stopped, and only for a project that may run.
//! What is applied joins the history of Resource Tools, which undoes and redoes it.

use super::super::apply::{Direction, answered, batch_of, publish};
use super::super::unattended::SCENE_CHANGES;
use super::super::{BUSY, Change, NEEDS_ENGINE, STALE};
use super::{Listing, Msg, Stage, State, listing};
use crate::studio::assets::NO_PROJECT;
use crate::studio::build::spawn;
use crate::studio::trust::{self, SAFE_MODE, Warrant};
use crate::studio::{DockTab, Message, Studio};
use builder::{ComposeError, Composition, Inspection, Proposal, SceneEdit, compose, inspect};
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

const PUBLISHING: &str = "The build is being activated · try again in a moment";
const NO_STATE: &str = "Frameworks has no folder to work in";
const NOTHING: &str = "These edits change nothing";
const APPLIED: &str = "The scene was changed · Undo restores what was there";

/// What a preview was asked for: it answers for this and for nothing else.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ticket {
    pub(super) operation: u64,
    /// The choices of project and engine it was asked under.
    pub(super) epoch: u64,
    pub(super) project: PathBuf,
}

const fn say(message: Msg) -> Message {
    Message::ResourceTools(super::super::Msg::Compose(message))
}

/// What one asking of the engine takes off the thread of the interface.
struct Asking {
    /// Where Frameworks keeps its state.
    root: PathBuf,
    engine: PathBuf,
    project: PathBuf,
    scene: String,
    edits: Vec<SceneEdit>,
    warrant: Option<Warrant>,
    ticket: Ticket,
    cancel: Arc<AtomicBool>,
}

impl Asking {
    fn request(&self) -> Composition<'_> {
        Composition {
            root: &self.root,
            engine: Some(&self.engine),
            project: &self.project,
            scene: &self.scene,
            edits: &self.edits,
        }
    }
}

/// What a worker ended with, in words. What was stopped says nothing.
fn settled<T>(answer: Result<Result<T, ComposeError>, &str>) -> Result<Arc<T>, String> {
    match answer {
        Ok(Ok(made)) => Ok(Arc::new(made)),
        Ok(Err(ComposeError::Cancelled)) => Err(String::new()),
        Ok(Err(why)) => Err(why.to_string()),
        Err(why) => Err(why.to_owned()),
    }
}

/// What the worker of a preview runs: the engine, only while the grant still holds.
pub(super) fn granted(
    warrant: Option<&Warrant>,
    request: &Composition<'_>,
    cancel: &AtomicBool,
) -> Result<Proposal, ComposeError> {
    trust::check(warrant).map_err(ComposeError::Failed)?;
    compose(request, cancel)
}

impl Studio {
    /// The scenes are read again each time their panel is asked for, and the files that
    /// arrived in the project meanwhile are imported.
    pub(in crate::studio) fn dock_opened(&mut self, tab: DockTab) -> Task<Message> {
        match tab {
            DockTab::Scene => Task::batch([self.read_composition(), self.take_in()]),
            _ => Task::none(),
        }
    }

    /// Offer the files an import added to the panel that read `project`; what it has
    /// chosen, loaded and staged stays.
    pub(in crate::studio) fn files_arrived(&mut self, project: &Path, found: &Listing) {
        let state = &mut self.resources.composing;
        if state.project.as_deref() == Some(project)
            && let Some(Ok(held)) = &mut state.listing
        {
            let held = Arc::make_mut(held);
            held.resources.clone_from(&found.resources);
            held.broken.clone_from(&found.broken);
        }
    }

    /// Read the scenes of the project in use, off the thread of the interface.
    pub(in crate::studio) fn read_composition(&mut self) -> Task<Message> {
        let Some(root) = self.resource_project() else {
            return Task::none();
        };
        self.history_for(&root);
        if self.resources.project.as_ref() != Some(&root) {
            self.status = BUSY;
            return Task::none();
        }
        let operation = self.operation();
        let state = &mut self.resources.composing;
        state.project = Some(root.clone());
        state.reading = operation;
        let project = root.clone();
        spawn(
            move || listing::read(&root),
            move |answer| {
                let found = answer.map_err(str::to_owned).and_then(|found| found);
                say(Msg::Read(operation, project, found.map(Arc::new)))
            },
        )
    }

    /// Why the engine cannot be asked or the project written now, or nothing.
    pub(in crate::studio) fn composition_blocked(&self) -> Option<&'static str> {
        if self.project_folder().is_none() {
            return Some(NO_PROJECT);
        }
        if self.resources.busy {
            return Some(BUSY);
        }
        if self.stranger().is_some() {
            return Some(SAFE_MODE);
        }
        if self.build.publishing() {
            return Some(PUBLISHING);
        }
        let engine = crate::studio::run::project::engine(self.prefs.engine.as_deref());
        engine.is_err().then_some(NEEDS_ENGINE)
    }

    /// Take what one asking of the engine needs and set the panel to wait for it as `stage`
    /// says, or note why it cannot be asked.
    fn ask_composition(&mut self, stage: fn(Ticket) -> Stage) -> Option<Asking> {
        let blocked = self.composition_blocked();
        let project = self.resource_project()?;
        self.composition()?;
        let state_folder = self.state_folder();
        let engine = crate::studio::run::project::engine(self.prefs.engine.as_deref());
        let warrant = self.warrant();
        let epoch = self.build.epoch;
        let operation = self.operation();
        let held: &mut State = &mut self.resources.composing;
        if !matches!(held.stage, Stage::Idle | Stage::Proposed(..)) {
            return None;
        }
        let scene = held.scene.clone()?;
        let (None, Some(root), Ok(engine)) = (blocked, state_folder, engine) else {
            held.note = Some(blocked.map_or(NO_STATE, |why| why).to_owned());
            return None;
        };
        held.stop();
        held.note = None;
        held.picking = None;
        let ticket = Ticket {
            operation,
            epoch,
            project: project.clone(),
        };
        held.stage = stage(ticket.clone());
        Some(Asking {
            root,
            engine,
            project,
            scene,
            edits: held.staged.clone(),
            warrant,
            ticket,
            cancel: Arc::clone(&held.cancel),
        })
    }

    pub(super) fn preview_composition(&mut self) -> Task<Message> {
        if self.resources.composing.staged.is_empty() {
            return Task::none();
        }
        let Some(asking) = self.ask_composition(Stage::Running) else {
            return Task::none();
        };
        let ticket = asking.ticket.clone();
        spawn(
            move || granted(asking.warrant.as_ref(), &asking.request(), &asking.cancel),
            move |answer| say(Msg::Previewed(ticket, settled(answer))),
        )
    }

    /// Read the properties of the chosen node, as the staged edits leave them.
    pub(super) fn inspect_composition(&mut self) -> Task<Message> {
        let chosen = self.composition().and_then(|held| {
            let at = held.chosen()?;
            Some(held.tree.path(at))
        });
        let Some(node) = chosen else {
            return Task::none();
        };
        let Some(asking) = self.ask_composition(Stage::Reading) else {
            return Task::none();
        };
        let ticket = asking.ticket.clone();
        spawn(
            move || {
                trust::check(asking.warrant.as_ref()).map_err(ComposeError::Failed)?;
                inspect(&asking.request(), &node, &asking.cancel)
            },
            move |answer| say(Msg::Inspected(ticket, settled(answer))),
        )
    }

    pub(super) fn composition_inspected(
        &mut self,
        ticket: &Ticket,
        read: Result<Arc<Inspection>, String>,
    ) {
        let admitted = self.composition_admitted(ticket);
        let held = &mut self.resources.composing;
        if !matches!(&held.stage, Stage::Reading(asked) if asked == ticket) {
            return;
        }
        held.stage = Stage::Idle;
        match read {
            Ok(read) if admitted => held.properties.read = Some(read),
            Ok(_) => held.note = Some(STALE.to_owned()),
            Err(why) => held.note = Some(why).filter(|why| !why.is_empty()),
        }
    }

    /// Whether what `ticket` was asked for is still what would be asked now.
    fn composition_admitted(&self, ticket: &Ticket) -> bool {
        self.resource_project().as_ref() == Some(&ticket.project)
            && self.stranger().is_none()
            && self.build.epoch == ticket.epoch
    }

    pub(super) fn composition_previewed(
        &mut self,
        ticket: &Ticket,
        proposed: Result<Arc<Proposal>, String>,
    ) {
        let admitted = self.composition_admitted(ticket);
        let held = &mut self.resources.composing;
        if !matches!(&held.stage, Stage::Running(asked) if asked == ticket) {
            return;
        }
        held.stage = Stage::Idle;
        match proposed {
            Ok(proposal) if admitted => {
                held.note = proposal.is_empty().then(|| NOTHING.to_owned());
                held.stage = Stage::Proposed(proposal, ticket.clone());
            }
            Ok(_) => held.note = Some(STALE.to_owned()),
            Err(why) => held.note = Some(why).filter(|why| !why.is_empty()),
        }
    }

    /// Write exactly what was previewed.
    pub(super) fn apply_composition(&mut self) -> Task<Message> {
        let blocked = self.composition_blocked();
        if self.composition().is_none() {
            return Task::none();
        }
        let Stage::Proposed(proposal, ticket) = self.resources.composing.stage.clone() else {
            return Task::none();
        };
        if proposal.is_empty() {
            return Task::none();
        }
        let state = self.state_folder();
        let engine = crate::studio::run::project::engine(self.prefs.engine.as_deref());
        let warrant = self.admitted();
        let admitted = self.composition_admitted(&ticket);
        let (None, Some(state), Ok(engine), Some(warrant)) = (blocked, state, engine, warrant)
        else {
            let held = &mut self.resources.composing;
            held.note = Some(blocked.map_or(NO_STATE, |why| why).to_owned());
            return Task::none();
        };
        if !admitted {
            let held = &mut self.resources.composing;
            held.stop();
            held.note = Some(STALE.to_owned());
            return Task::none();
        }
        let project = ticket.project;
        let batch = batch_of(&proposal);
        let change = Change {
            name: String::from(SCENE_CHANGES),
            batch: batch.clone(),
            made: None,
        };
        let operation = self.begin_write(project.clone(), Some((change, Direction::Forward)));
        let held = &mut self.resources.composing;
        held.stage = Stage::Applying(operation);
        held.note = None;
        spawn(
            move || {
                let still = || proposal.unchanged(&project);
                // The panel has no Cancel for a write.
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

    /// A write of resources settled: what was read or proposed may be of what was there before.
    pub(in crate::studio::resource_tools) fn composed_after_write(
        &mut self,
        operation: u64,
        project: &Path,
        published: &Result<(), String>,
    ) -> Task<Message> {
        let held = &mut self.resources.composing;
        if held.project.as_deref() != Some(project) {
            return Task::none();
        }
        let own = matches!(held.stage, Stage::Applying(asked) if asked == operation);
        if let Err(why) = published {
            if own {
                held.stage = Stage::Idle;
                held.note = Some(why.clone());
            }
            return Task::none();
        }
        held.stop();
        held.properties.read = None;
        if own {
            held.staged.clear();
            held.note = Some(APPLIED.to_owned());
            self.status = APPLIED;
        }
        if self.resource_project().as_deref() == Some(project) {
            self.read_composition()
        } else {
            Task::none()
        }
    }
}
