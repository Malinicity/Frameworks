//! Running the built game under the debugger.
//!
//! Run builds when the build in front is not current, starts the engine on a
//! project the editor owns and lets the game go. The game stops where a node
//! marked with a breakpoint is about to act, or when asked; the stop leads to
//! the node. Nothing here interprets the graph: the game is the compiled
//! library, and the debugger reads its real frames.

pub(super) mod project;
mod report;
#[cfg(test)]
mod tests;
mod worker;

use super::build::{Line, Target};
use super::{Message, Studio};
use builder::Level;
use debugger::{Launch, Stop};
use iced::Task;
use iced::futures::channel::oneshot;
use project::Site;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use worker::{Command, Event, Handle};

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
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
    pub(in crate::studio) target: Option<Target>,
}

pub struct State {
    standing: Standing,
    token: u64,
    worker: Option<Handle>,
    sites: Vec<Site>,
    /// The revision of the document the running game was built from.
    revision: u64,
    pub(in crate::studio) stopped: Option<Place>,
    /// Instances that reached a breakpoint of this run, oldest first.
    pub(in crate::studio) instances: Vec<u64>,
    /// The instance whose breakpoints are the only ones that stop the game.
    pub(in crate::studio) only: Option<u64>,
    log: PathBuf,
}

/// More than this many are not a list anyone chooses from.
const INSTANCES: usize = 24;

impl State {
    pub(super) fn new() -> Self {
        Self {
            standing: Standing::Idle,
            token: 0,
            worker: None,
            sites: Vec::new(),
            revision: 0,
            stopped: None,
            instances: Vec::new(),
            only: None,
            log: PathBuf::new(),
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
    pub(in crate::studio) fn stale(&self, revision: u64) -> bool {
        self.worker.is_some() && self.revision != revision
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

    /// The generated files that hold the code of nodes: the only places a
    /// stop is of any use.
    fn scope(&self) -> Vec<String> {
        let mut files: Vec<String> = Vec::new();
        for site in &self.sites {
            if !files.contains(&site.file) {
                files.push(site.file.clone());
            }
        }
        files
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
                    self.status = "Stopped · the game was ended";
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

    /// Run the build that was just made.
    pub(super) fn launch_run(&mut self) -> Task<Message> {
        let launched = self.start_session();
        match launched {
            Ok(task) => task,
            Err(why) => {
                self.run.end();
                self.status = "The game could not be started · see Output";
                self.build.lines = vec![Line {
                    level: Level::Error,
                    text: why,
                    target: None,
                }];
                Task::none()
            }
        }
    }

    fn start_session(&mut self) -> Result<Task<Message>, String> {
        let engine = project::engine(self.prefs.engine.as_deref()).map_err(String::from)?;
        let state = super::build::store_root()
            .and_then(|root| root.parent().map(std::path::Path::to_path_buf))
            .ok_or("There is no state folder to run in")?;
        let game = project::game(self.prefs.project.as_deref(), state.join("run"))?;
        let product = self
            .build
            .product
            .clone()
            .ok_or("There is no built library to run")?;
        project::prepare(&game, &product.generation).map_err(|error| error.to_string())?;
        self.run.sites = project::sites(&product.generated, &product.crate_dir);
        // A release library keeps public symbols only: no line can be resolved.
        let debug = product.profile == builder::Profile::Debug;
        let points = if debug {
            self.breakpoints()
        } else {
            Vec::new()
        };
        self.run.log = state.join("engine.log");
        let symbols = product
            .generation
            .library
            .parent()
            .map(std::path::Path::to_path_buf)
            .ok_or("The library has no folder")?;
        let launch = Launch {
            program: engine,
            arguments: vec!["--path".into(), game.dir().as_os_str().to_owned()],
            log: self.run.log.clone(),
            library: String::from("frameworks_game_"),
            symbols: vec![symbols],
            pause: Arc::new(AtomicBool::new(false)),
        };
        let worker =
            Handle::start(launch, points, self.run.scope()).map_err(|error| error.to_string())?;
        self.run.token += 1;
        self.run.worker = Some(worker);
        self.run.revision = self.build.stamp;
        self.run.stopped = None;
        self.status = match (debug, &game) {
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
                ..
            } => {
                self.run.end();
                self.status = "The game ended · see Output";
                self.build.lines = self.engine_lines(code);
                Task::none()
            }
            Event::Stopped {
                stop,
                instance,
                passed,
            } => {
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
                let go = place.target.map(Target::message);
                self.run.standing = Standing::Stopped;
                self.status = "Stopped · the game is held before the node acts";
                self.dock = super::DockTab::Debugger;
                self.run.stopped = Some(place);
                go.map_or_else(Task::none, Task::done)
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
