//! Tools > Resource Tools…: run a tool of the project on the nodes chosen in a scene, see what it
//! would change, and apply exactly that. The tool runs in a process of its own on a copy, so
//! looking changes nothing; applying writes what was shown and can be undone and redone from here.
//! Every answer carries what was asked, and answers nothing else.

use super::assets::{self, Found, NO_PROJECT};
use super::build::spawn;
use super::files::Dialog;
use super::trust::{self, SAFE_MODE, Warrant};
use super::{Message, Studio};
use crate::storage::resource_tools::{Aside, Batch};
use builder::{Chosen, Proposal, Request, ToolError, preview};
mod apply;
pub(in crate::studio) mod compose;
mod legacy;
mod selection;
#[cfg(test)]
mod tests;

pub use apply::Pending;
use iced::Task;
pub use legacy::Looked;
pub use selection::Picked;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const NEEDS_BUILD: &str =
    "Build the project first: Resource Tools runs the tools of the last build";
const NEEDS_ENGINE: &str = "Godot is needed to run a tool · open File > Preferences and choose it";
const NO_TOOLS: &str = "The last build of this project has no tools";
const STALE: &str = "The build or the project changed since the preview. Preview again";
const BUSY: &str = "Another change of resources is in progress";
/// Why the project is neither run nor exported.
pub(in crate::studio) const UNIMPORTED: &str =
    "Files moved and Godot has not imported them yet · Tools > Resource Tools > Import again";

/// What a preview was asked for: it answers for this and for nothing else.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ticket {
    operation: u64,
    open: u64,
    revision: u64,
    generation: u64,
    /// The choices of project and engine it was asked under.
    epoch: u64,
    project: PathBuf,
}

/// What the dialog is doing.
#[derive(Clone, Debug)]
pub enum Stage {
    Idle,
    Running(u64),
    Proposed(Arc<Proposal>, Ticket),
    Applying,
}

/// The tool and the nodes chosen, what was proposed, and how it went.
#[derive(Debug)]
pub struct Form {
    pub tools: Vec<(String, String)>,
    pub tool: Option<usize>,
    pub found: Option<Result<Arc<Found>, String>>,
    scene: Option<Picked>,
    /// The nodes chosen in the scene, in the order they were chosen.
    nodes: Vec<Chosen>,
    pub stage: Stage,
    pub note: Option<String>,
    /// What earlier versions left in the project, when something.
    pub legacy: Option<builder::Legacy>,
    /// Those of its folders that are not recognised, with everything in them.
    pub aside: Vec<Aside>,
    /// Whether an earlier change was cut off and waits to be recovered.
    pub interrupted: bool,
    /// Which opening of the dialog this is, and which choice in it.
    open: u64,
    revision: u64,
    cancel: Arc<AtomicBool>,
}

impl Drop for Form {
    /// A tool that is still running when the dialog goes is stopped, and what it leaves is
    /// dropped by whoever made it.
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

/// What was applied in this project, to be undone and redone.
#[derive(Debug, Default)]
pub struct History {
    project: Option<PathBuf>,
    done: Vec<Batch>,
    at: usize,
    busy: bool,
    /// Projects whose files moved and were not imported again.
    unimported: Vec<PathBuf>,
    /// The scene being composed; its edits are applied and undone through this history.
    composing: compose::State,
}

impl History {
    pub const fn busy(&self) -> bool {
        self.busy
    }

    pub fn can_undo(&self) -> bool {
        !self.busy && self.at > 0
    }

    pub fn can_redo(&self) -> bool {
        !self.busy && self.at < self.done.len()
    }

    /// Drop the scene being composed and stop what was asked about it.
    pub(in crate::studio) fn close_composition(&mut self) {
        self.composing = compose::State::default();
    }

    /// Whether the project of this history waits for its import.
    pub fn needs_import(&self) -> bool {
        let held = self.project.as_ref();
        held.is_some_and(|project| self.unimported.contains(project))
    }
}

#[derive(Clone, Debug)]
pub enum Msg {
    Open,
    /// The scenes of a project, for one opening of the dialog.
    Read(u64, PathBuf, Result<Arc<Found>, String>),
    Tool(usize),
    Scene(usize),
    Node(usize),
    Preview,
    Previewed(Ticket, Result<Arc<Proposal>, String>),
    Apply,
    /// What was done, whether the files were published and the project imported again.
    Applied(u64, Result<(), String>, Result<(), String>),
    Undo,
    Redo,
    /// Import a project again after an import that failed.
    Import,
    /// Recover the change that was cut off.
    Recover,
    /// Take away what earlier versions left in the project.
    RemoveLegacy,
    /// Move an unrecognised folder of theirs, by its place in the list, to a copy.
    SetAside(usize),
    /// What was found in a project, for one opening of the dialog.
    Looked(u64, PathBuf, Box<Looked>),
    Removed(u64, Result<Vec<String>, String>),
    /// The panel that composes a scene.
    Compose(compose::Msg),
}

/// What the worker of a preview runs: the tool of the project, only while its
/// grant still holds.
fn granted_preview(
    warrant: Option<&Warrant>,
    request: &Request<'_>,
    cancel: &AtomicBool,
) -> Result<Proposal, ToolError> {
    trust::check(warrant).map_err(ToolError::Failed)?;
    preview(request, cancel)
}

impl Form {
    /// Anything that was proposed was for what was chosen before.
    fn changed(&mut self) {
        self.cancel.store(true, Ordering::Release);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.revision = self.revision.wrapping_add(1);
        self.stage = Stage::Idle;
        self.note = None;
    }
}

impl Studio {
    fn resource_form(&mut self) -> Option<&mut Form> {
        match &mut self.files.dialog {
            Some(Dialog::ResourceTools(form)) => Some(form),
            _ => None,
        }
    }

    pub(in crate::studio) fn state_folder(&self) -> Option<PathBuf> {
        let store = self.build.store.as_deref()?;
        Some(store.parent()?.to_path_buf())
    }

    fn resource_project(&self) -> Option<PathBuf> {
        let folder = self.project_folder();
        folder.map(|folder| folder.path().to_path_buf())
    }

    fn operation(&mut self) -> u64 {
        self.checks = self.checks.wrapping_add(1);
        self.checks
    }

    /// Whether files of the project in use moved and were not imported again.
    pub(in crate::studio) fn import_pending(&self) -> bool {
        let project = self.resource_project();
        project.is_some_and(|project| self.resources.unimported.contains(&project))
    }

    /// Why a tool cannot be run now, or nothing.
    pub(super) fn tools_blocked(&self, form: &Form) -> Option<&'static str> {
        if self.project_folder().is_none() {
            return Some(NO_PROJECT);
        }
        if self.resources.busy {
            return Some(BUSY);
        }
        // The dialog stays an inspection; the bar of the editor allows the rest.
        if self.stranger().is_some() {
            return Some(SAFE_MODE);
        }
        if super::run::project::engine(self.prefs.engine.as_deref()).is_err() {
            return Some(NEEDS_ENGINE);
        }
        if self.build.product.is_none() {
            return Some(NEEDS_BUILD);
        }
        if form.tools.is_empty() {
            return Some(NO_TOOLS);
        }
        self.admitted_kit().is_none().then_some(NEEDS_BUILD)
    }

    pub(super) fn resource_tools_message(&mut self, msg: Msg) -> Task<Message> {
        self.menu = None;
        self.submenu = None;
        match msg {
            Msg::Open => return self.open_resource_tools(),
            Msg::Read(open, project, found) => {
                let here = self.resource_project() == Some(project);
                if let Some(form) = self.resource_form()
                    && here
                    && form.open == open
                {
                    form.found = Some(found);
                    form.follow();
                }
            }
            Msg::Tool(at) => {
                if let Some(form) = self.resource_form() {
                    form.tool = Some(at);
                    form.changed();
                }
            }
            Msg::Scene(at) => {
                if let Some(form) = self.resource_form() {
                    form.pick_scene(at);
                }
            }
            Msg::Node(at) => {
                if let Some(form) = self.resource_form() {
                    form.pick_node(at);
                }
            }
            Msg::Preview => return self.preview_tool(),
            Msg::Previewed(ticket, proposed) => self.previewed(ticket, proposed),
            Msg::Apply => return self.apply_proposal(),
            Msg::Applied(operation, published, imported) => {
                return self.applied(operation, (published, imported));
            }
            Msg::Import => return self.import_again(),
            Msg::Recover => return self.recover_change(),
            Msg::RemoveLegacy => return self.take_legacy(None),
            Msg::SetAside(at) => return self.take_legacy(Some(at)),
            Msg::Looked(open, project, found) => self.looked(open, project, *found),
            Msg::Removed(operation, done) => return self.removed(operation, done),
            Msg::Undo => return self.replay(false),
            Msg::Redo => return self.replay(true),
            Msg::Compose(msg) => return self.compose_message(msg),
        }
        Task::none()
    }

    /// Take the history of the project in `root`. What belongs to another project is not undone
    /// in this one; a change that is being written keeps its history until it settles.
    fn history_for(&mut self, root: &std::path::Path) {
        if self.resources.project.as_deref() != Some(root) && !self.resources.busy {
            self.resources = History {
                project: Some(root.to_path_buf()),
                unimported: std::mem::take(&mut self.resources.unimported),
                ..History::default()
            };
        }
    }

    fn read_scenes(open: u64, root: PathBuf) -> Task<Message> {
        let project = root.clone();
        spawn(
            move || assets::read(&root, None),
            move |answer| {
                let found = answer.map_err(str::to_owned).and_then(|found| found);
                Message::ResourceTools(Msg::Read(open, project, found))
            },
        )
    }

    fn open_resource_tools(&mut self) -> Task<Message> {
        if self.files.dialog.is_some() {
            return Task::none();
        }
        let Some(root) = self.resource_project() else {
            self.status = NO_PROJECT;
            return Task::none();
        };
        self.history_for(&root);
        let tools = match self.build.product.as_ref() {
            Some(product) => product.tools.offered(),
            None => Vec::new(),
        };
        let open = self.operation();
        let mut form = Form {
            tools,
            tool: None,
            found: None,
            scene: None,
            nodes: Vec::new(),
            stage: Stage::Idle,
            note: None,
            legacy: None,
            aside: Vec::new(),
            interrupted: false,
            open,
            revision: 0,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        form.tool = (form.tools.len() == 1).then_some(0);
        self.files.ask(Dialog::ResourceTools(Box::new(form)));
        // A change that was cut off is shown; recovering it is asked for.
        Task::batch([
            Self::read_scenes(open, root.clone()),
            self.look_at(open, root),
        ])
    }

    fn preview_tool(&mut self) -> Task<Message> {
        let Some(project) = self.resource_project() else {
            return Task::none();
        };
        let blocked = match &self.files.dialog {
            Some(Dialog::ResourceTools(form)) => self.tools_blocked(form),
            _ => return Task::none(),
        };
        let (state, engine) = (
            self.state_folder(),
            super::run::project::engine(self.prefs.engine.as_deref()),
        );
        let generation = self.admitted_kit().cloned();
        let loads = match &self.build.product {
            Some(held) => held.tools.loads(),
            None => Vec::new(),
        };
        let operation = self.operation();
        let warrant = self.warrant();
        let epoch = self.build.epoch;
        let Some(form) = self.resource_form() else {
            return Task::none();
        };
        let (Some(at), None, Some(state), Ok(engine), Some(generation)) =
            (form.tool, blocked, state, engine, generation)
        else {
            form.note =
                Some(blocked.map_or_else(|| String::from("Choose a tool first"), str::to_owned));
            return Task::none();
        };
        let Some((class, function)) = form.tools.get(at).cloned() else {
            return Task::none();
        };
        let (scene, chosen) = (form.scene_path().map(str::to_owned), form.chosen());
        form.changed();
        form.stage = Stage::Running(operation);
        let ticket = Ticket {
            operation,
            open: form.open,
            revision: form.revision,
            generation: generation.number(),
            epoch,
            project: project.clone(),
        };
        let cancel = Arc::clone(&form.cancel);
        spawn(
            move || {
                let request = Request {
                    root: &state,
                    engine: Some(&engine),
                    project: &project,
                    generation: &generation,
                    loads: &loads,
                    class: &class,
                    function: &function,
                    scene: scene.as_deref().map(|scene| (scene, chosen.as_slice())),
                };
                granted_preview(warrant.as_ref(), &request, &cancel)
            },
            move |answer| {
                let made = match answer {
                    Ok(Ok(proposal)) => Ok(Arc::new(proposal)),
                    Ok(Err(ToolError::Cancelled)) | Err(_) => Err(String::new()),
                    Ok(Err(ToolError::Failed(why))) => Err(why),
                };
                Message::ResourceTools(Msg::Previewed(ticket, made))
            },
        )
    }

    /// Whether what `ticket` was asked for is still what would be asked now.
    fn still_admitted(&self, ticket: &Ticket) -> bool {
        let kit = self.admitted_kit().map(builder::Generation::number);
        self.resource_project().as_ref() == Some(&ticket.project)
            && self.stranger().is_none()
            && self.build.epoch == ticket.epoch
            && kit == Some(ticket.generation)
    }

    fn previewed(&mut self, ticket: Ticket, proposed: Result<Arc<Proposal>, String>) {
        let admitted = self.still_admitted(&ticket);
        let form = self.resource_form().filter(|form| {
            (form.open, form.revision) == (ticket.open, ticket.revision)
                && matches!(form.stage, Stage::Running(held) if held == ticket.operation)
        });
        let Some(form) = form else {
            return;
        };
        form.stage = Stage::Idle;
        match proposed {
            Ok(proposal) if admitted => {
                form.note = proposal
                    .is_empty()
                    .then(|| String::from("The tool found nothing to change"));
                form.stage = Stage::Proposed(proposal, ticket);
            }
            Ok(_) => form.note = Some(STALE.to_owned()),
            // A tool that was stopped says nothing.
            Err(why) => form.note = Some(why).filter(|why| !why.is_empty()),
        }
    }
}
