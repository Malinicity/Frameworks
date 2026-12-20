//! Running the built game under the debugger.
//!
//! Run builds when the build in front is not current, starts the engine on a
//! project the editor owns and lets the game go. The game stops where a node
//! marked with a breakpoint is about to act, or when asked; the stop leads to
//! the node. Nothing here interprets the graph: the game is the compiled
//! library, and the debugger reads its real frames.

mod faults;
mod launch;
mod passed;
pub(super) mod project;
mod report;
mod sites;
mod tail;
#[cfg(test)]
mod tests;
mod values;
mod worker;

use super::build::{Line, Source, Target};
use super::workspace::Workspace;
use super::{Message, Studio};
use crate::graph::{Bubble, Lit};
use crate::storage::preferences::Fade;
use builder::Level;
use debugger::Stop;
use iced::Task;
use iced::futures::channel::oneshot;
use sites::Sites;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
pub(in crate::studio) use values::{Call, Reading};
use worker::{Command, Event, Handle};

/// Shows the construction of a class in a scene of its own.
const PREVIEW: &str = include_str!("run/preview.gd");

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    /// Show what this class makes of itself, apart from the game.
    Preview(String),
    /// The folder of a preview could not be removed.
    Kept(PathBuf),
    Stop,
    Pause,
    Resume,
    StepOver,
    StepInto,
    StepOut,
    /// Stop only for breakpoints that this instance reaches; none is all.
    Instance(Option<u64>),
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
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Standing {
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
    /// What the running game was built from.
    built: Option<Source>,
    pub(in crate::studio) stopped: Option<Place>,
    pub(in crate::studio) held: Held,
    /// What execution passed through lately.
    pub(in crate::studio) lit: Lit,
    /// The values followed from stop to stop.
    pub(in crate::studio) watches: Vec<(Target, compiler::Label)>,
    /// Instances that reached a breakpoint of this run, oldest first.
    pub(in crate::studio) instances: Vec<u64>,
    /// The instance whose breakpoints are the only ones that stop the game.
    pub(in crate::studio) only: Option<u64>,
    log: PathBuf,
    /// What the running game has printed, newest last.
    pub(in crate::studio) live: VecDeque<Line>,
    /// Tells the reader of the log that its game is over.
    ended: Arc<AtomicBool>,
    /// The class the next run shows instead of the game.
    preview: Option<String>,
    /// What the status says once the game prints: it does not start while
    /// Godot prepares the files of its project.
    waited: Option<&'static str>,
}

const PREPARING: &str = "Running your project · Godot is preparing its files";
const NOT_STARTED: &str = "Stopped · the game had not started";

/// More than this many are not a list anyone chooses from.
const INSTANCES: usize = 24;

impl State {
    pub(super) fn new() -> Self {
        Self {
            standing: Standing::Idle,
            token: 0,
            worker: None,
            sites: Arc::default(),
            built: None,
            stopped: None,
            instances: Vec::new(),
            held: Held::default(),
            lit: Lit::default(),
            watches: Vec::new(),
            only: None,
            log: PathBuf::new(),
            live: VecDeque::new(),
            ended: Arc::default(),
            preview: None,
            waited: None,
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

    pub(in crate::studio) fn active(&self) -> bool {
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

    #[cfg(test)]
    pub(super) fn start_waiting(&mut self) {
        self.standing = Standing::Building;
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
    pub(in crate::studio) const fn engine_label(&self) -> &'static str {
        match self.standing {
            Standing::Idle => "Godot 4.8 (Not running)",
            Standing::Building => "Godot 4.8 (Starting)",
            Standing::Running => "Godot 4.8 (Running)",
            Standing::Stopped => "Godot 4.8 (Stopped)",
        }
    }

    fn end(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.end();
        }
        self.ended.store(true, Ordering::Release);
        self.token += 1;
        self.standing = Standing::Idle;
        self.lit.hold(None);
        self.held = Held::default();
        self.stopped = None;
        self.instances.clear();
        self.only = None;
    }

    fn saw(&mut self, instance: u64) {
        if !self.instances.contains(&instance) {
            if self.instances.len() == INSTANCES {
                self.instances.remove(0);
            }
            self.instances.push(instance);
        }
    }
}

impl Studio {
    pub(super) fn run_message(&mut self, message: Msg) -> Task<Message> {
        match message {
            Msg::Preview(class) => {
                if self.run.active() || self.build.building() {
                    self.status = "Stop the game to preview a construction";
                    return Task::none();
                }
                self.run.preview = Some(class);
                self.run_message(Msg::Start)
            }
            Msg::Kept(dir) => {
                self.status = "A preview folder could not be removed · see Output";
                let held = crate::storage::display(&dir);
                self.said(&["A preview folder was left at ", &held].concat());
                Task::none()
            }
            Msg::Start => match self.run.standing {
                Standing::Idle if self.build.building() => {
                    self.status = "A build is running · press Run when it is done";
                    Task::none()
                }
                Standing::Idle => {
                    self.run.standing = Standing::Building;
                    self.status = "Building to run…";
                    self.build_front()
                }
                Standing::Stopped => self.ask(Command::Resume),
                Standing::Building | Standing::Running => Task::none(),
            },
            Msg::Stop => {
                if self.run.waiting() {
                    self.run.give_up();
                    return self.build_message(super::build::Msg::Cancel);
                }
                if self.run.active() {
                    self.run.end();
                    let (status, note) = match self.run.waited.take() {
                        Some(_) => (NOT_STARTED, "The run was stopped before the game started"),
                        None => (
                            "Stopped · the game was ended · see Output",
                            "The game was stopped",
                        ),
                    };
                    self.status = status;
                    self.said(note);
                }
                Task::none()
            }
            Msg::Pause => {
                if let Some(worker) = self.run.worker.as_ref().filter(|_| self.run.running()) {
                    worker.pause();
                }
                Task::none()
            }
            Msg::Resume => self.ask(Command::Resume),
            Msg::StepOver => self.ask(Command::Over),
            Msg::StepInto => self.ask(Command::Into),
            Msg::StepOut => self.ask(Command::Out),
            Msg::Instance(chosen) => {
                self.run.only = chosen;
                if let Some(worker) = &self.run.worker {
                    worker.select(chosen);
                }
                self.status = match chosen {
                    Some(_) => "Breakpoints stop only for the selected instance",
                    None => "Breakpoints stop for every instance",
                };
                Task::none()
            }
            Msg::Level(level) => self.show_level(level),
            Msg::Watch(target, label) => {
                let watched = (target, label);
                match self.run.watches.iter().position(|held| *held == watched) {
                    Some(at) => drop(self.run.watches.remove(at)),
                    None => self.run.watches.push(watched),
                }
                Task::none()
            }
            Msg::Event(token, event) => {
                if token == self.run.token && self.run.worker.is_some() {
                    return self.heard(*event);
                }
                Task::none()
            }
            Msg::Printed(token, printed) => {
                if token == self.run.token {
                    let held = self.run.waited.take();
                    if let Some(status) = held.filter(|_| self.status == PREPARING) {
                        self.status = status;
                    }
                    self.printed(printed);
                }
                Task::none()
            }
            Msg::Passed(token, passage) => {
                if token == self.run.token {
                    self.lit_by(&passage);
                }
                Task::none()
            }
            Msg::Fade(fade) => {
                self.prefs.fade = fade;
                self.run.lit.set_fade(fade.duration());
                self.store_preferences();
                Task::none()
            }
        }
    }

    /// Ask the session for its next stop.
    fn ask(&mut self, command: Command) -> Task<Message> {
        let allowed = match command {
            Command::Resume => self.run.worker.is_some() && !self.run.running(),
            Command::Over | Command::Into | Command::Out => self.run.stopped_now(),
        };
        let Some(worker) = self.run.worker.as_ref().filter(|_| allowed) else {
            return Task::none();
        };
        let (send, receive) = oneshot::channel();
        if !worker.ask(command, send) {
            self.run.end();
            return Task::none();
        }
        // A start says what it started; only going on from a stop replaces it.
        if self.run.stopped_now() {
            self.status = "Running · the game was resumed";
        }
        self.run.standing = Standing::Running;
        self.run.stopped = None;
        self.run.held = Held::default();
        self.run.lit.hold(None);
        let token = self.run.token;
        Task::perform(receive, move |result| {
            let event = match result {
                Ok(event) => event,
                Err(_gone) => Event::Failed(String::from("The debugging session ended")),
            };
            Message::Run(Msg::Event(token, Box::new(event)))
        })
    }

    fn heard(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Stopped {
                stop: Stop::Exited(code),
                unresolved,
                ..
            } => {
                self.run.end();
                self.status = "The game ended · see Output";
                self.said(&["The game ended with exit code ", &code.to_string()].concat());
                self.unresolved_lines(unresolved);
                Task::none()
            }
            Event::Stopped {
                stop,
                instance,
                levels,
                passed,
                unresolved,
            } => {
                self.unresolved_lines(unresolved);
                for other in passed.into_iter().chain(instance) {
                    self.run.saw(other);
                }
                let (reason, frame) = match stop {
                    Stop::Breakpoint { frame, .. } => ("Breakpoint", frame),
                    Stop::Stepped { frame } => ("Step", frame),
                    Stop::Paused { frame } => ("Paused", frame),
                    Stop::Exited(_) => return Task::none(),
                };
                let place = self.place_of(reason, &frame, instance);
                let go = place.targets.first().copied().map(Target::message);
                self.run.standing = Standing::Stopped;
                self.status = "Stopped · the game is held before the node acts";
                self.dock = super::DockTab::Debugger;
                self.run.stopped = Some(place);
                self.run.lit.hold(Some(Instant::now()));
                self.run.held = Held {
                    bubbles: self.bubbles(levels.first()),
                    levels,
                    shown: 0,
                };
                go.filter(|_| self.files.dialog.is_none())
                    .map_or_else(Task::none, Task::done)
            }
            Event::Failed(text) => {
                self.run.end();
                self.status = "The debugging session failed · see Output";
                self.build.lines = vec![Line {
                    level: Level::Error,
                    text,
                    target: None,
                }];
                Task::none()
            }
        }
    }
}
