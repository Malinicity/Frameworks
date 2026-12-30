//! Tools > Run Tool: run a tool of the project on the nodes chosen in a scene, see what it would
//! change, and apply exactly that. The tool runs in a process of its own on a copy, so looking
//! changes nothing; applying writes what was shown and can be undone, and redone from Tools > Tool
//! History. Every answer carries what was asked, and answers nothing else.

use super::assets::{self, Found, NO_PROJECT};
use super::build::spawn;
use super::files::Dialog;
use super::trust::{SAFE_MODE, Warrant};
use super::{Message, Studio};
use crate::storage::resource_tools::{Aside, Batch};
use builder::{Chosen, Proposal, ReportRow};
use compiler::{LeftOut, Tool};
mod apply;
mod arguments;
pub(in crate::studio) mod compose;
mod legacy;
mod opening;
mod preview;
mod report;
mod selection;
#[cfg(test)]
mod tests;
mod unattended;

pub use apply::Pending;
pub(in crate::studio) use apply::import as import_project;
use iced::Task;
pub use legacy::Looked;
pub use opening::Run;
#[cfg(test)]
use preview::granted_preview;
pub use selection::Picked;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
pub(crate) use unattended::Replayed;

const NEEDS_BUILD: &str =
    "Build the project first: Tools > Run Tool runs the tools of the last build";
const NEEDS_ENGINE: &str = "Godot is needed to run a tool · open File > Preferences and choose it";
const NO_TOOLS: &str = "The last build of this project has no tools";
const STALE: &str = "The build or the project changed since the preview. Preview again";
const BUSY: &str = "Another change of resources is in progress";
/// Why the project is neither run nor exported.
pub(in crate::studio) const UNIMPORTED: &str =
    "Files moved and Godot has not imported them yet · Tools > Tool History > Import again";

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
    /// What was proposed here was written.
    Applied,
}

/// The tool and the nodes chosen, what was proposed, and how it went.
#[derive(Debug)]
pub struct Form {
    pub tools: Vec<Tool>,
    /// The functions of the same build that are no tools, with why.
    pub left_out: Vec<LeftOut>,
    /// The tool this dialog runs; none for the history of what was applied.
    pub run: Option<Run>,
    pub tool: Option<usize>,
    /// What is written for each parameter of the chosen tool.
    pub values: Vec<String>,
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
    /// What the last look at the project found wrong with it, or could not see. No choice and no
    /// preview takes it away, which is why it is not the note.
    pub trouble: Option<String>,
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

/// One applied change, and what it is called where it is undone and redone.
#[derive(Clone, Debug)]
pub(super) struct Change {
    pub(super) name: String,
    pub(super) batch: Batch,
    /// The file the change made, which its batch cannot say.
    pub(super) made: Option<compose::Made>,
}

/// What was applied in this project, to be undone and redone.
#[derive(Debug, Default)]
pub struct History {
    project: Option<PathBuf>,
    done: Vec<Change>,
    at: usize,
    busy: bool,
    /// Projects whose files moved and were not imported again.
    unimported: Vec<PathBuf>,
    /// The scene being composed; its edits are applied and undone through this history.
    composing: compose::State,
    /// The report of the last preview of a tool, which stays while its rows are followed.
    pub report: Vec<ReportRow>,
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

    /// The change Undo would take back, by name.
    pub fn undoing(&self) -> Option<&str> {
        let held = self.done.get(self.at.checked_sub(1)?)?;
        Some(&held.name)
    }

    /// The change Redo would make again, by name.
    pub fn redoing(&self) -> Option<&str> {
        let held = self.done.get(self.at)?;
        Some(&held.name)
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
    /// Open the history of what was applied.
    Open,
    /// Open the run of the tool at this place of the last build, on the node at `on`: the scene,
    /// as `res://`, and the path of the node in it.
    Run {
        tool: usize,
        on: Option<(String, String)>,
    },
    /// Offer the scenes and nodes of a dialog that was opened on one.
    Change,
    /// The scenes of a project, for one opening of the dialog.
    Read(u64, PathBuf, Result<Arc<Found>, String>),
    /// What is written or chosen for the parameter at this place.
    Argument(usize, String),
    /// Go to what the row of the report at this place is about.
    Report(usize),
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

/// The preview of the dialog, for a session without a window.
pub(in crate::studio) fn previewed_for(
    warrant: Option<&Warrant>,
    request: &builder::Request<'_>,
    cancel: &AtomicBool,
) -> Result<Proposal, builder::ToolError> {
    preview::granted_preview(warrant, request, cancel)
}

/// The Apply of the dialog, for a session without a window, where the grant may
/// be that of one invocation: whether the files were written, and whether the
/// engine imported them again.
pub(in crate::studio) fn applied_for(
    warrant: Option<&Warrant>,
    (state, project, engine): (&Path, &Path, &Path),
    proposal: &Proposal,
    cancel: &AtomicBool,
) -> (Result<(), String>, Result<(), String>) {
    let batch = apply::batch_of(proposal);
    let still = || proposal.unchanged(project);
    apply::publish(warrant, (state, project, engine), &batch, cancel, still)
}

/// The name a tool goes by: that of its function, with its class when two would read alike.
pub(in crate::studio) fn tool_label(tools: &[Tool], at: usize) -> String {
    let Some(tool) = tools.get(at) else {
        return String::new();
    };
    let name = spelled(&tool.function);
    let alike = tools.iter().filter(|held| spelled(&held.function) == name);
    if alike.count() > 1 {
        [&name, " · ", &tool.class].concat()
    } else {
        name
    }
}

fn spelled(function: &str) -> String {
    let words = function.replace('_', " ");
    let mut letters = words.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => words,
    }
}

impl Studio {
    /// The tools of the last build.
    pub(in crate::studio) fn offered_tools(&self) -> Vec<Tool> {
        let product = self.build.product.as_ref();
        product.map_or_else(Vec::new, |product| product.tools.offered())
    }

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

    /// Keep whether the files of `project` still wait to be imported.
    pub(in crate::studio) fn note_import(&mut self, project: &Path, done: bool) {
        let unimported = &mut self.resources.unimported;
        unimported.retain(|held| held != project);
        if !done {
            unimported.push(project.to_path_buf());
        }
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
            Msg::Open => return self.open_dialog(None),
            Msg::Run { tool, on } => {
                self.resources.composing.unfolded = false;
                return self.open_dialog(Some((tool, on)));
            }
            Msg::Change => {
                if let Some(run) = self.resource_form().and_then(|form| form.run.as_mut()) {
                    run.picking = true;
                }
            }
            Msg::Read(open, project, found) => return self.scenes_read(open, &project, found),
            Msg::Argument(at, written) => {
                if let Some(form) = self.resource_form() {
                    form.write_argument(at, written);
                }
            }
            Msg::Report(at) => return self.lead(at),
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
}
