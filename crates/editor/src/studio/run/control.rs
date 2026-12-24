//! What the interface asks of a run, and what the run answers.

use super::worker::{Command, Event};
use super::{DebugView, Target};
use super::{Held, Msg, NOT_STARTED, PREPARING, Standing};
use crate::studio::build::Line;
use crate::studio::files::Purpose;
use crate::studio::{DockTab, Message, Studio};
use builder::Level;
use debugger::Stop;
use iced::Task;
use iced::futures::channel::oneshot;
use std::time::Instant;

impl Studio {
    pub(in crate::studio) fn run_message(&mut self, message: Msg) -> Task<Message> {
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
                    return self.build_message(crate::studio::build::Msg::Cancel);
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
            Msg::InstanceFilter(wanted) => {
                self.run.filter = wanted;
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
            Msg::View(view) => self.show_debugger(view),
            // A run that was stopped still sends what it read last.
            Msg::Traced(token) => {
                if token == self.run.traced.token {
                    self.run.traced.take(&self.run.sites);
                    self.take_logged();
                }
                Task::none()
            }
            Msg::Follow(token) => {
                self.run.traced.chosen = Some(token);
                let site = self.run.traced.site_of(token);
                match site.and_then(|site| self.run.sites.target_at(site)) {
                    Some(target) => self.goto(target),
                    None => Task::none(),
                }
            }
            Msg::Scope(scope) => {
                self.run.scope = scope;
                self.reset_dock_scroll()
            }
            Msg::Export => self.browse(Purpose::Profile),
            Msg::Points(message) => self.points_message(message),
        }
    }

    /// Bring the debugger forward on `view`.
    fn show_debugger(&mut self, view: DebugView) -> Task<Message> {
        self.run.view = view;
        self.dock = DockTab::Debugger;
        self.diagnostics = true;
        self.reset_dock_scroll()
    }

    /// Ask the session for its next stop.
    pub(super) fn ask(&mut self, command: Command) -> Task<Message> {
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

    pub(super) fn heard(&mut self, event: Event) -> Task<Message> {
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
                lived,
                passed,
                unresolved,
            } => {
                self.unresolved_lines(unresolved);
                if let Some(generated) = self.run.generated.clone() {
                    self.run.lived(&generated.map.classes, &lived);
                }
                for other in passed.into_iter().chain(instance) {
                    self.run.saw(other);
                }
                let (reason, frame) = match stop {
                    Stop::Breakpoint { frame, .. } => {
                        self.run.view = DebugView::Execution;
                        ("Breakpoint", frame)
                    }
                    Stop::Stepped { frame } => ("Step", frame),
                    Stop::Paused { frame } => ("Paused", frame),
                    Stop::Exited(_) => return Task::none(),
                };
                self.run.traced.take(&self.run.sites);
                self.take_logged();
                let place = self.place_of(reason, &frame, instance);
                let go = place.targets.first().copied().map(Target::message);
                self.run.standing = Standing::Stopped;
                self.status = place.held();
                self.dock = DockTab::Debugger;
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
