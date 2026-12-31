//! Composing a scene of the project: its hierarchy is shown, edits are staged on it, the engine
//! makes them on a copy, and what it proposes is applied, undone and redone as Resource Tools
//! does. Looking and staging run nothing.

mod clips;
mod flow;
mod form;
mod heir;
mod listing;
mod properties;
#[cfg(test)]
mod tests;
mod tree;

use crate::studio::Studio;
pub use builder::Origin;
use builder::{Inspection, Looping, Proposal, SceneEdit};
pub use clips::Written;
pub use flow::Ticket;
pub use form::{Field, Space, Typed, parents};
#[cfg(test)]
pub use heir::Asked;
pub use heir::{Form, Heir, Made};
pub use listing::Listing;
pub(in crate::studio) use listing::read as read_files;
pub use properties::{Change, Properties};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
pub use tree::{Node, Tree};

const GONE: &str = "The scene being composed is gone · the staged edits were discarded";
const DROPPED: &str = "The scene changed · staged edits that no longer fit were discarded";
const BUSY_APPLYING: &str = "The edits are being applied";
const STAGED_FIRST: &str = "Apply or discard the staged edits to run a tool on a node";
const NOT_WRITTEN: &str =
    "No tool can be run on this node · the scene does not write it, or it cannot be read";

/// A list of choices that opens under its button.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pick {
    Scene,
    /// The scene to put an instance of.
    Instance,
    /// The node to move under.
    Parent,
}

/// What the panel is doing.
#[derive(Clone, Debug, Default)]
pub enum Stage {
    #[default]
    Idle,
    Running(Ticket),
    /// The properties of a node being read.
    Reading(Ticket),
    Proposed(Arc<Proposal>, Ticket),
    /// The write awaited, by its operation.
    Applying(u64),
}

#[derive(Clone, Debug)]
pub enum Msg {
    /// Read the scenes of the project again.
    Refresh,
    /// The scenes of a project, for one asking.
    Read(u64, PathBuf, Result<Arc<Listing>, String>),
    Pick(Pick),
    Scene(String),
    Select(String),
    /// Choose a node and show under its row what can be run on it, or hide that.
    Unfold(String),
    Type(Field, String),
    Add,
    Instance(String),
    Remove,
    /// Bake the navigation mesh of the chosen region.
    Bake,
    Rename,
    Reparent(String),
    /// Change places with the sibling before or after.
    Shift(bool),
    Space(Space),
    Transform,
    /// Take back the last staged edit.
    Unstage,
    Discard,
    Preview,
    Stop,
    Previewed(Ticket, Result<Arc<Proposal>, String>),
    Apply,
    /// Read the properties of the chosen node.
    Inspect,
    Inspected(Ticket, Result<Arc<Inspection>, String>),
    Property(Change),
    /// Make the chosen node one of the written class.
    Retype,
    MakeLocal,
    /// Make the nodes of the scene this one inherits its own.
    ClearInheritance,
    CopyClips,
    RenameClip,
    AddTrack,
    DropTrack,
    Loop(Looping),
    /// Whether keying adds to the clip the player holds instead of replacing it.
    KeepTracks(bool),
    Key,
    Heir(Heir),
}

#[derive(Debug, Default)]
pub struct State {
    /// The project that was read.
    project: Option<PathBuf>,
    pub listing: Option<Result<Arc<Listing>, String>>,
    /// The `res://` path of the scene being composed.
    pub scene: Option<String>,
    /// The edits not applied yet, in order.
    pub staged: Vec<SceneEdit>,
    /// The nodes of the scene with those edits made: of `listing`, `scene` and `staged`.
    pub tree: Tree,
    /// The chosen node, by its place once the staged edits are made.
    selected: String,
    /// Whether what can be run on the chosen node is shown under its row.
    pub unfolded: bool,
    pub typed: Typed,
    pub properties: Properties,
    /// The tracks of the clip being keyed.
    pub tracks: Vec<Written>,
    /// How the clip is to loop, when chosen.
    pub looping: Option<Looping>,
    /// Whether keying keeps the tracks the clip already has.
    pub keep: bool,
    /// The form of a scene that inherits this one, while it is open.
    pub heir: Option<Form>,
    pub picking: Option<Pick>,
    /// The space of the transform fields, when chosen over what the class says.
    space: Option<Space>,
    pub stage: Stage,
    pub note: Option<String>,
    /// The reading awaited.
    reading: u64,
    cancel: Arc<AtomicBool>,
}

impl Drop for State {
    /// A preview that is still running when its project goes is stopped.
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl State {
    /// The commands the menu of the node at `at` offers, besides the tools.
    pub fn menu(&self, at: usize) -> Vec<(&'static str, Msg)> {
        let Some(node) = self.tree.node(at) else {
            return Vec::new();
        };
        let instance = matches!(node.origin, Origin::Instance(_));
        if node.parent.is_none() {
            // A root written as an instance is one that inherits.
            let clear = instance.then_some(("Clear inheritance", Msg::ClearInheritance));
            let heir = ("New inherited scene…", Msg::Heir(Heir::Open));
            return std::iter::once(heir).chain(clear).collect();
        }
        instance
            .then_some(("Make local", Msg::MakeLocal))
            .into_iter()
            .collect()
    }

    /// The chosen node; the root when there is none or it is gone.
    pub fn chosen(&self) -> Option<usize> {
        let held = self.tree.find(&self.selected);
        held.or_else(|| self.tree.find("."))
    }

    /// What a tool is told it was run on, for the node at `path` of the hierarchy, or why it
    /// cannot be. A tool works on the scene as it is on disk: with edits staged a place here may
    /// name another node there, and a node the scene does not write cannot be chosen.
    pub fn runnable(&self, path: &str) -> Result<(String, String), &'static str> {
        if !self.staged.is_empty() {
            return Err(STAGED_FIRST);
        }
        let listing = self.listing.as_ref().and_then(|held| held.as_ref().ok());
        let scene = self.scene.as_deref();
        let written = listing.zip(scene).and_then(|(listing, scene)| {
            let mut nodes = listing.scene(scene)?.nodes.iter();
            let found = nodes.any(|node| node.path == path && node.held.is_some());
            found.then(|| (scene.to_owned(), path.to_owned()))
        });
        written.ok_or(NOT_WRITTEN)
    }

    /// Whatever was proposed or is being asked was for the edits as they were.
    fn stop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.stage = Stage::Idle;
    }

    /// Build the hierarchy from what was read and what is staged, leaving out the staged edits
    /// from the first one that no longer fits.
    fn rebuild(&mut self) {
        let listing = self.listing.as_ref().and_then(|held| held.as_ref().ok());
        let found = listing
            .zip(self.scene.as_deref())
            .and_then(|(listing, path)| Some((listing, listing.scene(path)?)));
        let Some((listing, scene)) = found else {
            self.tree = Tree::default();
            return;
        };
        let mut tree = Tree::new(&scene.nodes);
        tree.foresee(&|base, path| listing.origin_in(base, path));
        let class_of = |path: &str| listing.class_of(path);
        let fitting = self.staged.iter();
        let fitting = { fitting }.take_while(|edit| tree.apply(edit, &class_of).is_ok());
        let kept = fitting.count();
        if kept < self.staged.len() {
            self.staged.truncate(kept);
            self.note = Some(DROPPED.to_owned());
        }
        self.tree = tree;
    }

    /// Take a new reading of the project.
    fn read(&mut self, listing: Result<Arc<Listing>, String>) {
        // The write that is awaited is followed by a reading of what it left.
        if matches!(self.stage, Stage::Applying(_)) {
            return;
        }
        let written = |held: &Option<Result<Arc<Listing>, String>>| {
            let listing = held.as_ref()?.as_ref().ok()?;
            listing.scene(self.scene.as_deref()?).cloned()
        };
        let before = written(&self.listing);
        // A value may have changed where the nodes did not.
        self.properties.read = None;
        let listing = Some(listing);
        let after = written(&listing);
        self.listing = listing;
        if before != after {
            self.stop();
        }
        if self.scene.is_some() && after.is_none() {
            self.scene = None;
            self.staged.clear();
            self.note = Some(GONE.to_owned());
        }
        self.rebuild();
    }

    fn choose_scene(&mut self, path: String) {
        // What is staged is of the scene it was staged on.
        if !self.staged.is_empty() {
            return;
        }
        self.stop();
        self.scene = Some(path);
        self.properties = Properties::default();
        self.tracks.clear();
        self.heir = None;
        self.picking = None;
        self.note = None;
        self.rebuild();
        self.select(String::from("."));
    }

    fn select(&mut self, path: String) {
        if self.selected != path {
            self.properties.open = None;
            self.properties.typed.clear();
        }
        self.selected = path;
        self.unfolded = false;
        self.picking = None;
        self.space = None;
        let name = self.chosen().and_then(|at| self.tree.node(at));
        self.typed = Typed {
            rename: name.map_or_else(String::new, |node| node.name.clone()),
            ..Typed::default()
        };
    }

    fn unfold(&mut self, path: String) {
        // What is typed about the node already chosen stays.
        if self.tree.find(&path) == self.chosen() {
            self.unfolded = !self.unfolded;
        } else {
            self.select(path);
            self.unfolded = true;
        }
    }

    /// Stage `edit`, or say why it cannot be.
    fn stage_edit(&mut self, edit: SceneEdit) {
        if matches!(self.stage, Stage::Applying(_)) {
            self.note = Some(BUSY_APPLYING.to_owned());
            return;
        }
        let listing = self.listing.as_ref().and_then(|held| held.as_ref().ok());
        let class_of =
            |path: &str| listing.map_or_else(String::new, |listing| listing.class_of(path));
        match self.tree.apply(&edit, &class_of) {
            Ok(selected) => {
                self.stop();
                // What was read holds for the other properties of the nodes where they are.
                if !matches!(edit, SceneEdit::Set { .. } | SceneEdit::Reset { .. }) {
                    self.properties.read = None;
                }
                if matches!(edit, SceneEdit::Key(_)) {
                    self.tracks.clear();
                }
                self.staged.push(edit);
                self.note = None;
                self.select(selected);
            }
            Err(why) => {
                self.picking = None;
                self.note = Some(why.to_string());
            }
        }
    }

    /// Take back the last staged edit, or all of them.
    fn unstage(&mut self, all: bool) {
        if matches!(self.stage, Stage::Applying(_)) {
            return;
        }
        self.stop();
        if all {
            self.staged.clear();
        } else {
            self.staged.pop();
        }
        self.properties.read = None;
        self.note = None;
        self.rebuild();
        // The place may name another node now, or none.
        self.select(self.selected.clone());
    }
}

impl Studio {
    /// The composition of the project in use, when it was read.
    pub(in crate::studio) fn composition(&self) -> Option<&State> {
        // It is dropped when the project changes, so what was read is of the one in use.
        // Nothing here reads the disk, for the view.
        let held = &self.resources.composing;
        let read = self.project_path().is_some() && held.project.is_some();
        read.then_some(held)
    }

    pub(super) fn compose_message(&mut self, message: Msg) -> iced::Task<crate::studio::Message> {
        match message {
            Msg::Refresh => return self.read_composition(),
            Msg::Read(operation, project, listing) => {
                let here = self.composition().is_some();
                let held = &mut self.resources.composing;
                if here && held.reading == operation && held.project.as_ref() == Some(&project) {
                    held.read(listing);
                }
                return iced::Task::none();
            }
            Msg::Preview => return self.preview_composition(),
            Msg::Previewed(ticket, proposed) => {
                self.composition_previewed(&ticket, proposed);
                return iced::Task::none();
            }
            Msg::Apply => return self.apply_composition(),
            Msg::Heir(message) => return self.heir_message(message),
            Msg::Inspect => return self.inspect_composition(),
            Msg::Inspected(ticket, read) => {
                self.composition_inspected(&ticket, read);
                return iced::Task::none();
            }
            _ => {}
        }
        if self.composition().is_none() {
            return iced::Task::none();
        }
        let state = &mut self.resources.composing;
        match message {
            Msg::Pick(list) => {
                state.picking = (state.picking != Some(list)).then_some(list);
            }
            Msg::Scene(path) => state.choose_scene(path),
            Msg::Select(path) => state.select(path),
            Msg::Unfold(path) => state.unfold(path),
            Msg::Type(field, text) => state.typed.set(field, text),
            Msg::Space(space) => state.space = Some(space),
            Msg::Unstage => state.unstage(false),
            Msg::AddTrack => state.add_track(),
            Msg::DropTrack => drop(state.tracks.pop()),
            Msg::Loop(looping) => state.looping = Some(looping),
            // A kept clip loops as it did until a loop is chosen.
            Msg::KeepTracks(keep) => (state.keep, state.looping) = (keep, None),
            Msg::Discard => state.unstage(true),
            // A write that started is not stopped.
            Msg::Stop if matches!(state.stage, Stage::Running(_) | Stage::Reading(_)) => {
                state.stop();
            }
            message => {
                let asked = match message {
                    Msg::Property(change) => state.property_changed(change),
                    message => state.asked(message),
                };
                match asked {
                    Ok(Some(edit)) => state.stage_edit(edit),
                    Ok(None) => {}
                    Err(why) => state.note = Some(why),
                }
            }
        }
        iced::Task::none()
    }
}
