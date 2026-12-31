//! Running the built game under the debugger.
//!
//! Run builds when the build in front is not current, starts the engine on a
//! project the editor owns and lets the game go. The game stops where a node
//! marked with a breakpoint is about to act, or when asked; the stop leads to
//! the node. Nothing here interprets the graph: the game is the compiled
//! library, and the debugger reads its real frames.

mod clock;
mod control;
mod faults;
pub(in crate::studio) mod form;
mod instances;
mod judge;
mod launch;
mod passed;
mod peers;
mod pictures;
pub(in crate::studio) mod points;
mod printout;
mod profiled;
pub(super) mod project;
mod report;
mod since;
mod sites;
mod tail;
#[cfg(test)]
mod tests;
mod traced;
mod unattended;
mod values;
mod worker;

use super::build::{Documents, Line, Source, Target};
use super::workspace::Workspace;
use crate::graph::{Bubble, Lit};
use crate::storage::preferences::Fade;
pub(in crate::studio) use instances::Listed;
pub(in crate::studio) use peers::GAMES;
use peers::Peer;
pub(crate) use pictures::picture_folder;
#[cfg(test)]
pub(crate) use printout::WATCHED;
use since::Since;
use sites::Sites;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
pub use traced::Scope;
use traced::Traced;
pub(crate) use unattended::{Ending, Failed, Plan, Played, Point, UserData, ready};
pub(crate) use values::{Call, Reading};
pub(in crate::studio) use worker::importing;
use worker::{Event, Handle};

/// What the debugger tab shows.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DebugView {
    /// Where the game is stopped and what it holds.
    #[default]
    Execution,
    /// What its waits did.
    Trace,
    /// What its nodes and functions cost.
    Profiler,
    /// Every breakpoint of the open documents.
    Breakpoints,
    /// What the ability systems of the game hold.
    Abilities,
}

impl DebugView {
    pub(in crate::studio) const ALL: [Self; 5] = [
        Self::Execution,
        Self::Breakpoints,
        Self::Trace,
        Self::Profiler,
        Self::Abilities,
    ];

    pub(in crate::studio) const fn label(self) -> &'static str {
        match self {
            Self::Execution => "Execution",
            Self::Trace => "Async Trace",
            Self::Profiler => "Profiler",
            Self::Breakpoints => "Breakpoints",
            Self::Abilities => "Ability Systems",
        }
    }
}

/// Shows the construction of a class in a scene of its own.

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    /// Show what this class makes of itself, apart from the game.
    Preview(String),
    /// The folder of a preview could not be removed.
    Kept(PathBuf),
    /// End every game.
    Stop,
    /// End the selected game and no other.
    StopGame,
    /// Select the game of this number.
    Game(u32),
    /// Start one more game from the next Run.
    AddGame,
    /// Start one game fewer: the one at this place.
    RemoveGame(usize),
    /// The arguments the game at this place is started with.
    Arguments(usize, String),
    Pause,
    Resume,
    StepOver,
    StepInto,
    StepOut,
    /// Stop only for breakpoints that this instance reaches; none is all.
    Instance(Option<u64>),
    /// The same for this instance of the game of this number, which is
    /// selected for it.
    InstanceOf(u32, u64),
    /// The game of a session that could not be ended cleanly, and why.
    Unclosed(String),
    /// List the instances whose row holds this.
    InstanceFilter(String),
    /// Show what this call of the stack holds.
    Level(usize),
    /// Keep showing a value from stop to stop, or no longer.
    Watch(Target, compiler::Label),
    /// What the session with this token reported.
    Event(u64, Box<Event>),
    /// What the game of the session with this token printed.
    Printed(u64, tail::Printed),
    /// Where the game of the session with this token has been.
    Passed(u64, debugger::Passage),
    /// How long what execution passed through stays lit.
    Fade(Fade),
    /// Show this of the debugger.
    View(DebugView),
    /// The run with this token has more of its waits or costs to take.
    Traced(u64),
    /// Mark the lines of this continuation and go to the wait that armed it.
    Follow(u64),
    /// What the rows of the profiler are.
    Scope(Scope),
    /// Read the ability system of this node; none follows the selected
    /// instance.
    Inspect(Option<u64>),
    /// Write the profile to a file the user chooses.
    Export,
    /// Something asked of the list of breakpoints.
    Points(form::Msg),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Standing {
    #[default]
    Idle,
    /// Waiting for the build that Run asked for.
    Building,
    Running,
    Stopped,
}

/// Where the game is stopped.
#[derive(Clone, Debug)]
pub struct Place {
    pub(in crate::studio) reason: &'static str,
    pub(in crate::studio) function: Option<String>,
    pub(in crate::studio) position: Option<String>,
    pub(in crate::studio) instance: Option<u64>,
    /// The nodes the stopped line stands for; one, except where the code of
    /// two nodes was written as one line.
    pub(in crate::studio) targets: Vec<Target>,
}

/// What the calls of the last stop hold.
#[derive(Default)]
pub struct Held {
    /// Innermost first.
    pub(in crate::studio) levels: Vec<Call>,
    pub(in crate::studio) shown: usize,
    pub(in crate::studio) bubbles: Vec<Bubble>,
}

pub struct State {
    standing: Standing,
    token: u64,
    worker: Option<Handle>,
    sites: Arc<Sites>,
    generated: Option<Arc<compiler::Generated>>,
    /// What the running game was built from.
    built: Option<Source>,
    /// Those documents as they were read, kept for the rows of the last run.
    documents: Documents,
    pub(in crate::studio) stopped: Option<Place>,
    pub(in crate::studio) held: Held,
    /// What execution has passed through in this run.
    pub(in crate::studio) lit: Lit,
    /// The values followed from stop to stop.
    pub(in crate::studio) watches: Vec<(Target, compiler::Label)>,
    /// Instances of this run that ran or reached a breakpoint, oldest first.
    pub(in crate::studio) instances: Vec<u64>,
    /// What the game said of them.
    known: BTreeMap<u64, instances::Known>,
    /// How many games were started, which numbers the one that runs.
    pub(in crate::studio) runs: u64,
    /// What the list of instances is narrowed by.
    pub(in crate::studio) filter: String,
    /// The instance whose breakpoints are the only ones that stop the game.
    pub(in crate::studio) only: Option<u64>,
    /// The arguments the selected game was started with, beside those of all.
    arguments: String,
    log: PathBuf,
    /// What the running game has printed, newest last.
    pub(in crate::studio) live: VecDeque<Line>,
    /// What the breakpoints of this run do, shared with its session.
    rules: Arc<Mutex<judge::Rules>>,
    /// What its logpoints wrote, kept to be shown once the game is over.
    logged: VecDeque<Line>,
    /// The breakpoint of the list last gone to.
    pub(in crate::studio) visited: Option<Target>,
    /// What the breakpoint being written is to do.
    pub(in crate::studio) form: Option<form::Form>,
    /// Tells the reader of the log that its game is over.
    ended: Arc<AtomicBool>,
    /// The class the next run shows instead of the game.
    preview: Option<String>,
    /// The class the run that was launched shows instead of the game.
    shown: Option<String>,
    /// What the status says once the game prints: it does not start while
    /// Godot prepares the files of its project.
    waited: Option<&'static str>,
    pub(in crate::studio) view: DebugView,
    pub(in crate::studio) scope: Scope,
    /// The waits and costs of the last run.
    pub(in crate::studio) traced: Traced,
    /// What was edited since that run was built.
    pub(in crate::studio) since: Since,
    /// The number of the selected game, among those of the run.
    number: u32,
    /// The other games of the run.
    parked: Vec<Peer>,
    /// The last number given to a session or its record.
    issued: u64,
    /// The arguments of each game Run starts.
    pub(in crate::studio) launches: Vec<String>,
    /// Whether the output of a game of this run that ended is shown.
    told: bool,
}

const PREPARING: &str = "Running your project · Godot is preparing its files";
const NOT_STARTED: &str = "Stopped · the game had not started";

/// As many as the game tells of at once; the list is narrowed by its filter.
const INSTANCES: usize = 64;

impl State {
    pub(super) fn new() -> Self {
        Self {
            standing: Standing::Idle,
            token: 0,
            worker: None,
            sites: Arc::default(),
            generated: None,
            built: None,
            documents: Documents::default(),
            stopped: None,
            instances: Vec::new(),
            known: BTreeMap::new(),
            runs: 0,
            filter: String::new(),
            held: Held::default(),
            lit: Lit::default(),
            watches: Vec::new(),
            only: None,
            arguments: String::new(),
            log: PathBuf::new(),
            live: VecDeque::new(),
            rules: Arc::default(),
            logged: VecDeque::new(),
            visited: None,
            form: None,
            ended: Arc::default(),
            preview: None,
            shown: None,
            waited: None,
            view: DebugView::default(),
            scope: Scope::default(),
            traced: Traced::default(),
            since: Since::default(),
            number: 1,
            parked: Vec::new(),
            issued: 0,
            launches: vec![String::new()],
            told: false,
        }
    }

    pub(in crate::studio) fn label(&self) -> &'static str {
        match self.standing {
            Standing::Idle => "Not running",
            Standing::Building => "Building to run…",
            Standing::Running => "Running",
            Standing::Stopped => "Stopped",
        }
    }

    /// Whether any game of the run has not ended.
    pub(in crate::studio) fn active(&self) -> bool {
        self.active_here() || self.others_active()
    }

    /// Whether the selected game has not ended.
    pub(in crate::studio) fn active_here(&self) -> bool {
        self.standing != Standing::Idle
    }

    pub(in crate::studio) fn running(&self) -> bool {
        self.standing == Standing::Running
    }

    pub(in crate::studio) fn stopped_now(&self) -> bool {
        self.standing == Standing::Stopped
    }

    /// Whether the running game was built from an earlier document.
    pub(in crate::studio) fn stale(&self, workspace: &Workspace) -> bool {
        self.worker.is_some()
            && self
                .built
                .as_ref()
                .is_some_and(|source| !workspace.unchanged(source))
    }

    /// A game as it stands while it runs, with no process behind it.
    #[cfg(test)]
    pub(super) fn start_running(&mut self) {
        self.standing = Standing::Running;
    }

    #[cfg(test)]
    pub(super) fn start_waiting(&mut self) {
        self.standing = Standing::Building;
    }

    #[cfg(test)]
    pub(super) fn start_previewing(&mut self, class: &str) {
        self.shown = Some(String::from(class));
        self.start_running();
    }

    /// The class the waiting run is to show, when it is a preview.
    pub(super) fn previewing(&self) -> Option<&str> {
        self.preview.as_deref()
    }

    #[cfg(test)]
    pub(super) fn preview_waiting(&mut self, class: &str) {
        self.preview = Some(String::from(class));
        self.start_waiting();
    }

    /// Whether Run was asked and is waiting for the build.
    pub(super) fn waiting(&self) -> bool {
        self.standing == Standing::Building
    }

    pub(super) fn give_up(&mut self) {
        if self.waiting() {
            self.standing = Standing::Idle;
            self.preview = None;
        }
    }

    /// What the toolbar says about the engine.
    pub(in crate::studio) fn engine_label(&self) -> &'static str {
        match self.standing {
            Standing::Idle if self.others_active() => "Engine: On",
            Standing::Idle => "Engine: Off",
            Standing::Building => "Engine: Starting",
            Standing::Running => "Engine: On",
            // The debugger holds the game; "Off" would say it ended.
            Standing::Stopped => "Engine: Paused",
        }
    }

    fn end(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.end();
        }
        self.ended.store(true, Ordering::Release);
        self.token = self.issue();
        self.standing = Standing::Idle;
        self.lit.clear();
        self.held = Held::default();
        self.stopped = None;
        self.instances.clear();
        self.known.clear();
        self.only = None;
        // What was read last is what the game did as it closed.
        self.traced.take(&self.sites);
    }

    /// Where the site `site` of the last run leads.
    pub(in crate::studio) fn target_at(&self, site: u32) -> Option<Target> {
        self.sites.target_at(site)
    }

    /// Compare the documents with what the running game was built from.
    pub(super) fn follow_edits(&mut self, workspace: &Workspace) {
        self.since.refresh(workspace);
    }

    /// Whether the node of `target` was edited since the game that runs now
    /// was built.
    pub(in crate::studio) fn edited(&self, target: Target) -> bool {
        matches!(self.standing, Standing::Running | Standing::Stopped) && self.since.stale(target)
    }
}
