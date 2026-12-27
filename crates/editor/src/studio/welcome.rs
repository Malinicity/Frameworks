//! The welcome hub: which screen the editor shows, what was asked to be opened
//! and what looking at it found. Nothing here is the project in use.

mod adopt;
mod answers;
mod cards;
mod choose;
mod create;
pub(super) mod document;
mod enter;
pub(super) mod entry;
mod flow;
mod open;
mod publish;
mod recents;
mod route;
mod rows;
mod templates;
mod view;

pub use adopt::Pending;
pub use cards::Card;
pub(in crate::studio) use create::PUBLISHING;
pub(crate) use create::new_project;
pub use flow::Msg;
pub(in crate::studio) use flow::RECOVERING;
pub use open::{Decision, Interrupted};
use recents::Recents;
/// Said once a draft is open again, and its project with it.
pub(in crate::studio) const RECOVERED: &str = "Recovered unsaved work";
pub(in crate::studio) use view::SAMPLE;
#[cfg(test)]
pub(in crate::studio) use view::told;

use super::build::project::{Folder, same_file};
use super::trust::Consent;
use crate::storage::manifest::Manifest;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
/// The one surface of navigation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Screen {
    Welcome(Step),
    Workspace,
}

/// Where the user is in the hub.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Home,
    New,
    Inspecting,
    /// The one decision about a root that was not allowed to run.
    Trust,
    ChooseDocument,
    Upgrade,
    Repair,
    Review,
    Publishing,
}

/// What was asked. Every way into a project is one of these, and all of them
/// end in the one resolution.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Request {
    /// The manifest at `path` and no other. Locate asks this with the root of
    /// the recent project whose row the answer takes.
    OpenManifest {
        path: PathBuf,
        replacing: Option<PathBuf>,
    },
    OpenFolder(PathBuf),
    ImportFolder(PathBuf),
    Reopen(PathBuf),
}

impl Request {
    /// The file or folder that was asked for.
    pub fn path(&self) -> &Path {
        match self {
            Self::OpenManifest { path, .. } => path,
            Self::OpenFolder(path) | Self::ImportFolder(path) | Self::Reopen(path) => path,
        }
    }
}
/// A project a request found. It is not in use until it is activated.
#[derive(Clone, Debug)]
pub struct Candidate {
    root: PathBuf,
    request: Request,
    manifest: Option<Manifest>,
    documents: Vec<PathBuf>,
    /// Whether the stored preferences allow the root to run, as the worker that
    /// looked at it read them.
    granted: bool,
}

impl Candidate {
    /// The real folder of the project.
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub const fn request(&self) -> &Request {
        &self.request
    }

    /// The manifest as it was read, when the project has one.
    pub(crate) const fn manifest(&self) -> Option<&Manifest> {
        self.manifest.as_ref()
    }

    /// The documents of the folder. They are only looked for when their
    /// absence or a choice among them has to be shown.
    pub fn documents(&self) -> &[PathBuf] {
        &self.documents
    }
}

/// What the current step has to show.
#[derive(Clone, Debug)]
pub enum Shown {
    Nothing,
    /// What the request comes to, when it did not end in the Workspace.
    Decided(Box<Decision>),
    /// The project that waits for the decision to trust it; its root is the one
    /// to show in full.
    Trust(Box<Candidate>),
    /// A sound project that the editor could not take as it stands.
    Refused {
        path: PathBuf,
        why: &'static str,
    },
    /// The worker that was looking was lost: nothing is known.
    Lost,
}

/// Interrupted work that is being finished.
enum Recovering {
    /// A change of the files of the project at `root`.
    Files {
        id: u64,
        root: PathBuf,
    },
    Saves,
}

/// A decision made and the project it was made about. It holds only while the
/// same project is found again, and never past leaving the step.
struct Decided {
    consent: Consent,
    seen: Candidate,
}

impl Decided {
    fn covers(&self, found: &Candidate) -> bool {
        same_file(&self.seen.root, &found.root)
            && self.seen.manifest == found.manifest
            && self.seen.request == found.request
    }
}

/// The project a recovered document lies in, until it is entered.
struct Recovered {
    root: PathBuf,
    /// The recovered document, to stay in front.
    key: u64,
    asked: bool,
}

/// The resolution that is running.
struct Flight {
    id: u64,
    cancel: Arc<AtomicBool>,
}

pub struct Hub {
    screen: Screen,
    /// Whether leaving the hub returns to the Workspace it was asked from.
    from_workspace: bool,
    shown: Shown,
    /// The last request, so that it can be asked again.
    asked: Option<Request>,
    /// The identity of the newest request. None is used twice.
    issued: u64,
    flight: Option<Flight>,
    /// What the start asks to open, until it is taken or given up.
    startup: Option<Request>,
    /// The look for recovery drafts has not answered, and the start waits.
    scanning: bool,
    recovered: Option<Recovered>,
    recovering: Option<Recovering>,
    /// Why the last recovery of files did not finish.
    failure: Option<String>,
    /// The project that waits for the one in use to be closed.
    entering: Option<Request>,
    /// The decision that the running or waiting look is to be entered with.
    decided: Option<Box<Decided>>,
    /// The location chosen for a new project, for its form to show.
    parent: Option<PathBuf>,
    /// What a review without a catalog asked, to be asked again from Home once
    /// the catalog is prepared.
    reinspect: Option<Request>,
    form: create::Form,
    /// What the Upgrade or the Repair in front was asked to write.
    choice: choose::Choice,
    /// The review of an engine project that is being adopted.
    adoption: adopt::Adoption,
    /// The project in use whose project file names no startup document: its
    /// first graph is proposed as one.
    graphless: Option<PathBuf>,
    /// The project in use has no visual documents, and that is what is shown.
    bare: bool,
    recents: Recents,
}

impl Default for Hub {
    /// Already in the Workspace, which is where a start does not leave it.
    fn default() -> Self {
        Self {
            screen: Screen::Workspace,
            from_workspace: false,
            shown: Shown::Nothing,
            asked: None,
            issued: 0,
            flight: None,
            startup: None,
            scanning: false,
            recovered: None,
            recovering: None,
            failure: None,
            entering: None,
            decided: None,
            parent: None,
            reinspect: None,
            form: create::Form::default(),
            choice: choose::Choice::default(),
            adoption: adopt::Adoption::default(),
            graphless: None,
            bare: false,
            recents: Recents::default(),
        }
    }
}

impl Hub {
    /// The hub as the window starts: at Home, with what the start asks for.
    pub(super) fn at_start(
        startup: Option<Request>,
        scanning: bool,
        list: Option<PathBuf>,
    ) -> Self {
        Self {
            screen: Screen::Welcome(Step::Home),
            startup,
            scanning,
            recents: Recents::kept(list),
            ..Self::default()
        }
    }

    pub const fn screen(&self) -> Screen {
        self.screen
    }

    pub const fn shown(&self) -> &Shown {
        &self.shown
    }

    pub const fn asked(&self) -> Option<&Request> {
        self.asked.as_ref()
    }

    /// Whether a request, a recovery or a publication is running.
    pub const fn busy(&self) -> bool {
        self.flight.is_some() || self.recovering.is_some() || self.publishing()
    }

    pub fn recovery_failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    /// The recent projects, once they were read.
    #[cfg(test)]
    pub const fn projects(&self) -> Option<&crate::storage::recent_projects::List> {
        self.recents.list()
    }

    pub const fn recents(&self) -> &Recents {
        &self.recents
    }

    /// Whether Cancel leads back to the Workspace.
    pub const fn over_workspace(&self) -> bool {
        self.from_workspace
    }

    /// The review that waits for a catalog.
    pub const fn reinspect(&self) -> Option<&Request> {
        self.reinspect.as_ref()
    }

    /// Where a new project is to be made, once a folder was chosen for it.
    pub fn new_parent(&self) -> Option<&Path> {
        self.parent.as_deref()
    }

    pub(super) fn choose_parent(&mut self, folder: PathBuf) {
        self.parent = Some(folder);
        self.check_form();
    }

    /// The root whose files a recovery is writing.
    pub(super) fn recovering_root(&self) -> Option<&Path> {
        match &self.recovering {
            Some(Recovering::Files { root, .. }) => Some(root),
            _ => None,
        }
    }

    /// The Workspace comes forward, with nothing left to show of the hub.
    pub(super) fn show_workspace(&mut self) {
        self.screen = Screen::Workspace;
        self.shown = Shown::Nothing;
    }

    /// The project that names no startup document yet.
    pub(super) fn graphless(&self) -> Option<&Path> {
        self.graphless.as_deref()
    }

    /// Its first graph was proposed, or a startup document was written.
    pub(super) fn named_startup(&mut self) {
        self.graphless = None;
    }

    /// Whether a project waits for the one in use to be closed.
    pub(super) const fn switching(&self) -> bool {
        self.entering.is_some()
    }

    /// A document or another project takes the place of the empty panel.
    pub(super) const fn leave_bare(&mut self) {
        self.bare = false;
    }

    /// The drafts were looked for: the start no longer waits for that.
    pub(super) const fn scanned(&mut self) {
        self.scanning = false;
    }

    /// What the start asked for is given up.
    pub(super) fn give_up_start(&mut self) {
        self.startup = None;
    }

    /// The project that waited for another to be closed is given up.
    pub(super) fn abandon_switch(&mut self) {
        // Once the close is over the look is on its way, with its decision.
        if self.entering.take().is_some() {
            self.decided = None;
        }
    }

    fn stop(&mut self) {
        if let Some(flight) = self.flight.take() {
            flight.cancel.store(true, Ordering::Release);
        }
    }

    /// The first document recovered from a project names the one to open.
    pub(super) fn await_recovered(&mut self, root: PathBuf, key: u64) {
        if self.recovered.as_ref().is_none_or(|held| held.asked) {
            let asked = false;
            self.recovered = Some(Recovered { root, key, asked });
        }
    }

    /// Taking another draft is not going elsewhere for the project that an
    /// earlier one waits for.
    pub(super) fn taking_draft(&mut self) {
        let waiting = self.recovered.take().filter(|held| !held.asked);
        self.navigated();
        self.recovered = waiting;
    }

    /// The project of a recovered document, to be asked for once.
    fn ask_recovered(&mut self) -> Option<PathBuf> {
        let held = self.recovered.as_mut().filter(|held| !held.asked)?;
        held.asked = true;
        Some(held.root.clone())
    }

    /// The recovered document that waited for `folder` to be entered.
    fn entered_recovered(&mut self, folder: &Folder) -> Option<u64> {
        let held = self.recovered.take_if(|held| folder.is_at(&held.root))?;
        Some(held.key)
    }

    /// The user went somewhere else: what was asked before no longer counts.
    pub(super) fn navigated(&mut self) {
        self.startup = None;
        self.recovered = None;
        self.entering = None;
        self.decided = None;
        self.recents.close_menu();
        self.stop();
        self.adoption.abandon();
        if self.screen == Screen::Welcome(Step::Inspecting) {
            self.screen = self.origin();
        }
    }

    /// Where Cancel leads.
    const fn origin(&self) -> Screen {
        if self.from_workspace {
            Screen::Workspace
        } else {
            Screen::Welcome(Step::Home)
        }
    }
}
