//! Tools > Resource Tools…: run a tool of the project on the nodes chosen in a scene, see what it
//! would change, and apply exactly that. The tool runs in a process of its own on a copy, so
//! looking changes nothing; applying writes what was shown and can be undone and redone from here.

use super::assets::{self, Found, NO_PROJECT};
use super::build::spawn;
use super::files::Dialog;
use super::{Message, Studio};
use crate::storage::resource_tools::{Batch, recover};
use builder::{Chosen, Proposal, Request, ToolError, preview};
mod apply;

pub use apply::Pending;
use iced::Task;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const NEEDS_BUILD: &str =
    "Build the project first: Resource Tools runs the tools of the last build";
const NEEDS_ENGINE: &str = "Godot is needed to run a tool · open File > Preferences and choose it";
const NEEDS_TRUST: &str = "Trust the project first: a tool loads the native code of its extensions";
const NO_TOOLS: &str = "The last build of this project has no tools";
const STALE: &str = "The build changed since the preview. Preview again";
const BUSY: &str = "Another change of resources is in progress";

/// What the dialog is doing.
#[derive(Clone, Debug)]
pub enum Stage {
    Idle,
    Running,
    Proposed(Arc<Proposal>, u64),
    Applying,
}

/// The tool and the nodes chosen, what was proposed, and how it went.
#[derive(Debug)]
pub struct Form {
    pub tools: Vec<(String, String)>,
    pub tool: Option<usize>,
    pub found: Option<Result<Arc<Found>, String>>,
    pub scene: Option<usize>,
    /// The nodes chosen in the scene, in the order they were chosen.
    pub nodes: Vec<usize>,
    pub stage: Stage,
    pub note: Option<String>,
    /// What earlier versions left in the project, when something.
    pub legacy: Option<builder::Legacy>,
    token: u64,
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
}

#[derive(Clone, Debug)]
pub enum Msg {
    Open,
    Read(u64, Result<Arc<Found>, String>),
    Tool(usize),
    Scene(usize),
    Node(usize),
    Preview,
    Previewed(u64, Result<Arc<Proposal>, String>),
    Apply,
    /// What was done, whether the files were published and the project imported again.
    Applied(u64, Result<(), String>, Result<(), String>),
    Undo,
    Redo,
    /// Take away what earlier versions left in the project.
    RemoveLegacy,
    Removed(u64, Result<Vec<String>, String>),
}

impl Form {
    /// The chosen nodes as the tool is told of them.
    fn chosen(&self) -> Vec<Chosen> {
        let found = self.found.as_ref().and_then(|found| found.as_ref().ok());
        let asset = self.scene.and_then(|at| found?.assets.get(at));
        let Some(asset) = asset else {
            return Vec::new();
        };
        let nodes = self.nodes.iter().filter_map(|at| asset.nodes.get(*at));
        let known = nodes.filter_map(|node| Some((node, node.held.as_ref()?)));
        known
            .map(|(node, held)| Chosen {
                node: node.path.clone(),
                class: held.class.clone(),
            })
            .collect()
    }

    pub fn scene_path(&self) -> Option<&str> {
        let found = self.found.as_ref()?.as_ref().ok()?;
        Some(found.assets.get(self.scene?)?.path.as_str())
    }

    /// Anything that was proposed was for what was chosen before.
    fn changed(&mut self) {
        self.cancel.store(true, Ordering::Release);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.token = self.token.wrapping_add(1);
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

    fn state_folder(&self) -> Option<PathBuf> {
        let store = self.build.store.as_deref()?;
        Some(store.parent()?.to_path_buf())
    }

    /// Why a tool cannot be run now, or nothing.
    pub(super) fn tools_blocked(&self, form: &Form) -> Option<&'static str> {
        let project = self.project_folder()?;
        if self.resources.busy {
            return Some(BUSY);
        }
        if !super::trust::may_run(project.path()) {
            return Some(NEEDS_TRUST);
        }
        if super::run::project::engine(self.prefs.engine.as_deref()).is_err() {
            return Some(NEEDS_ENGINE);
        }
        if self.build.product.is_none() {
            return Some(NEEDS_BUILD);
        }
        form.tools.is_empty().then_some(NO_TOOLS)
    }

    pub(super) fn resource_tools_message(&mut self, msg: Msg) -> Task<Message> {
        self.menu = None;
        self.submenu = None;
        match msg {
            Msg::Open => return self.open_resource_tools(),
            Msg::Read(token, found) => {
                if let Some(form) = self.resource_form()
                    && form.token == token
                {
                    form.found = Some(found);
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
                    form.scene = (form.scene != Some(at)).then_some(at);
                    form.nodes.clear();
                    form.changed();
                }
            }
            Msg::Node(at) => {
                if let Some(form) = self.resource_form() {
                    match form.nodes.iter().position(|held| *held == at) {
                        Some(place) => drop(form.nodes.remove(place)),
                        None => form.nodes.push(at),
                    }
                    form.changed();
                }
            }
            Msg::Preview => return self.preview_tool(),
            Msg::Previewed(token, proposed) => self.previewed(token, proposed),
            Msg::Apply => return self.apply_proposal(),
            Msg::Applied(token, published, imported) => {
                return self.applied(token, (published, imported));
            }
            Msg::RemoveLegacy => return self.remove_legacy(),
            Msg::Removed(token, done) => return self.removed(token, done),
            Msg::Undo => return self.replay(false),
            Msg::Redo => return self.replay(true),
        }
        Task::none()
    }

    fn open_resource_tools(&mut self) -> Task<Message> {
        if self.files.dialog.is_some() {
            return Task::none();
        }
        let Some(folder) = self.project_folder() else {
            self.status = NO_PROJECT;
            return Task::none();
        };
        let root = folder.path().to_path_buf();
        // What belongs to another project is not undone in this one.
        if self.resources.project.as_deref() != Some(root.as_path()) {
            self.resources = History {
                project: Some(root.clone()),
                ..History::default()
            };
        }
        let tools = match self.build.product.as_ref() {
            Some(product) => product.tools.offered(),
            None => Vec::new(),
        };
        self.checks = self.checks.wrapping_add(1);
        let token = self.checks;
        let mut form = Form {
            tools,
            tool: None,
            found: None,
            scene: None,
            nodes: Vec::new(),
            stage: Stage::Idle,
            note: None,
            legacy: builder::find(&root).ok().filter(|found| !found.is_empty()),
            token,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        // A change that was cut off is settled before a new one is allowed.
        form.note = self.state_folder().and_then(|state| recover(&state));
        form.tool = (form.tools.len() == 1).then_some(0);
        self.files.ask(Dialog::ResourceTools(Box::new(form)));
        spawn(
            move || assets::read(&root, None),
            move |answer| {
                let found = answer.map_err(str::to_owned).and_then(|found| found);
                Message::ResourceTools(Msg::Read(token, found))
            },
        )
    }

    fn preview_tool(&mut self) -> Task<Message> {
        let Some(folder) = self.project_folder() else {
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
        let generation = match self.build.product.as_ref().map(|product| &product.tools) {
            Some(super::build::tools::Kit::Built(generation, _)) => Some((**generation).clone()),
            _ => None,
        };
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
        form.stage = Stage::Running;
        let (token, cancel) = (form.token, Arc::clone(&form.cancel));
        let project = folder.path().to_path_buf();
        spawn(
            move || {
                let request = Request {
                    root: &state,
                    engine: Some(&engine),
                    project: &project,
                    generation: &generation,
                    class: &class,
                    function: &function,
                    scene: scene.as_deref().map(|scene| (scene, chosen.as_slice())),
                };
                preview(&request, &cancel)
            },
            move |answer| {
                let made = match answer {
                    Ok(Ok(proposal)) => Ok(Arc::new(proposal)),
                    Ok(Err(ToolError::Cancelled)) | Err(_) => Err(String::new()),
                    Ok(Err(ToolError::Failed(why))) => Err(why),
                };
                Message::ResourceTools(Msg::Previewed(token, made))
            },
        )
    }

    fn previewed(&mut self, token: u64, proposed: Result<Arc<Proposal>, String>) {
        let number = match self.build.product.as_ref().map(|product| &product.tools) {
            Some(super::build::tools::Kit::Built(generation, _)) => generation.number(),
            _ => 0,
        };
        let Some(form) = self.resource_form().filter(|form| form.token == token) else {
            return;
        };
        match proposed {
            Ok(proposal) => {
                form.note = proposal
                    .is_empty()
                    .then(|| String::from("The tool found nothing to change"));
                form.stage = Stage::Proposed(proposal, number);
            }
            Err(why) => {
                form.stage = Stage::Idle;
                // A tool that was stopped says nothing.
                form.note = Some(why).filter(|why| !why.is_empty());
            }
        }
    }
}
