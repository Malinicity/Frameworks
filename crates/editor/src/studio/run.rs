//! Running the built game under the debugger.
//!
//! Run builds when the build in front is not current, starts the engine on a
//! project the editor owns and lets the game go. The game stops where a node
//! marked with a breakpoint is about to act, or when asked; the stop leads to
//! the node. Nothing here interprets the graph: the game is the compiled
//! library, and the debugger reads its real frames.

mod faults;
pub(super) mod project;
mod report;
mod sites;
#[cfg(test)]
mod tests;
mod worker;

use super::build::{Destination, End, Line, Source, Target, Timed};
use super::workspace::Workspace;
use super::{Message, Studio};
use builder::Level;
use debugger::{Launch, Stop};
use iced::Task;
use iced::futures::channel::oneshot;
use sites::Sites;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use worker::{Command, Event, Handle};

/// Shows the construction of a class in a scene of its own.
const PREVIEW: &str = include_str!("run/preview.gd");

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    /// Show what this class makes of itself, apart from the game.
    Preview(String),
    Stop,
    Pause,
    Resume,
    StepOver,
    StepInto,
    StepOut,
    /// Stop only for breakpoints that this instance reaches; none is all.
    Instance(Option<u64>),
    /// What the session with this token reported.
    Event(u64, Box<Event>),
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

pub struct State {
    standing: Standing,
    token: u64,
    worker: Option<Handle>,
    sites: Arc<Sites>,
    /// What the running game was built from.
    built: Option<Source>,
    pub(in crate::studio) stopped: Option<Place>,
    /// Instances that reached a breakpoint of this run, oldest first.
    pub(in crate::studio) instances: Vec<u64>,
    /// The instance whose breakpoints are the only ones that stop the game.
    pub(in crate::studio) only: Option<u64>,
    log: PathBuf,
    /// The class the next run shows instead of the game.
    preview: Option<String>,
}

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
            only: None,
            log: PathBuf::new(),
            preview: None,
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
        self.token += 1;
        self.standing = Standing::Idle;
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
                    self.status = "Stopped · the game was ended · see Output";
                    self.said("The game was stopped");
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
            Msg::Event(token, event) => {
                if token == self.run.token && self.run.worker.is_some() {
                    return self.heard(*event);
                }
                Task::none()
            }
        }
    }

    /// Run the build that was just installed as `library`.
    pub(super) fn launch_run(&mut self, library: Arc<builder::Installed>) -> Task<Message> {
        // No request is admitted between an installation and its launch.
        let request = self.build.request();
        let started = Instant::now();
        let launched = self.start_session(library);
        self.note_stage(request, Timed::Launch, Some(started.elapsed()));
        match launched {
            Ok(task) => {
                self.note_end(request, End::Launched);
                task
            }
            Err(why) => {
                self.run.end();
                self.status = "The game could not be started · see Output";
                self.build.lines = vec![Line {
                    level: Level::Error,
                    text: why,
                    target: None,
                }];
                self.note_end(request, End::NotLaunched);
                Task::none()
            }
        }
    }

    /// Start the engine on the project the build was asked for, with what was
    /// resolved then: nothing is looked up again here.
    fn start_session(&mut self, library: Arc<builder::Installed>) -> Result<Task<Message>, String> {
        let product = self
            .build
            .product
            .clone()
            .ok_or("There is no built library to run")?;
        let settings = &product.settings;
        let Destination::Run(game) = &settings.destination else {
            return Err(String::from("The build was not made to be run"));
        };
        let state = self
            .build
            .store
            .as_deref()
            .and_then(std::path::Path::parent)
            .map(std::path::Path::to_path_buf)
            .ok_or("There is no state folder to run in")?;
        self.run.sites = Arc::new(Sites::new(&product.generated, &product.crate_dir));
        // A release library keeps public symbols only: no line can be resolved.
        let debug = settings.profile == builder::Profile::Debug;
        let points = if debug {
            self.report_missing_sites(&product.source);
            self.breakpoints()
        } else {
            Vec::new()
        };
        self.run.log = state.join("engine.log");
        let symbols = product
            .generation
            .library()
            .parent()
            .map(std::path::Path::to_path_buf)
            .ok_or("The library has no folder")?;
        let mut arguments = vec!["--path".into(), game.dir().as_os_str().to_owned()];
        let preview = self.run.preview.take();
        if let Some(class) = &preview {
            let script = state.join("preview.gd");
            std::fs::write(&script, PREVIEW).map_err(|error| error.to_string())?;
            arguments.extend(["--script".into(), script.into(), "--".into(), class.into()]);
        }
        let launch = Launch {
            program: settings.engine.clone(),
            arguments,
            log: self.run.log.clone(),
            library: Some(library.library().to_path_buf()),
            symbols: vec![symbols],
            pause: Arc::new(AtomicBool::new(false)),
        };
        let sites = Arc::clone(&self.run.sites);
        let worker = Handle::start(launch, points, sites, Some(library))
            .map_err(|error| error.to_string())?;
        self.run.token += 1;
        self.run.worker = Some(worker);
        self.run.built = Some(product.source.clone());
        self.run.stopped = None;
        if preview.is_some() {
            self.status = "Showing what the class makes · see Output";
            return Ok(self.ask(Command::Resume));
        }
        self.status = match (debug, game) {
            (false, _) => "Running a release build · breakpoints need a debug build",
            (true, project::Game::Own(_)) => "Running your project · its main scene was started",
            (true, project::Game::Sandbox(_)) => {
                "Running the sandbox · choose your project in File > Preferences to run it instead"
            }
        };
        Ok(self.ask(Command::Resume))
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
