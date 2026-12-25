//! What the interface asks of a run, and what the run answers.

use super::worker::{Command, Event};
use super::{DebugView, Target};
use super::{GAMES, Held, Msg, PREPARING, Standing};
use crate::studio::build::Line;
use crate::studio::files::Purpose;
use crate::studio::{DockTab, Message, Studio};
use builder::Level;
use debugger::Stop;
use iced::Task;
use iced::futures::channel::oneshot;
use std::time::Instant;

impl Studio {
    /// Run again with what the documents say now. A running game cannot take a
    /// new library, so it is ended first. A preview is shown again.
    pub(in crate::studio) fn run_again(&mut self) -> Task<Message> {
        let shown = self.run.shown.clone();
        let stopped = self.run_message(Msg::Stop);
        self.run.preview = shown;
        Task::batch([stopped, self.run_message(Msg::Start)])
    }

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
                Standing::Idle if self.run.others_active() => {
                    self.status = "Other games are still running · Stop ends them all";
                    Task::none()
                }
                Standing::Idle => {
                    self.run.forget_games();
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
                self.stop_games();
                Task::none()
            }
            Msg::StopGame => self.stop_game(),
            Msg::Game(number) => {
                let select = self.select_game(number);
                Task::batch([select, self.reset_dock_scroll()])
            }
            Msg::AddGame => {
                if self.run.launches.len() < GAMES {
                    self.run.launches.push(String::new());
                }
                Task::none()
            }
            Msg::RemoveGame(at) => {
                if self.run.launches.len() > 1 && at < self.run.launches.len() {
                    self.run.launches.remove(at);
                }
                Task::none()
            }
            Msg::Arguments(at, written) => {
                if let Some(held) = self.run.launches.get_mut(at) {
                    *held = written;
                }
                Task::none()
            }
            Msg::Pause => {
                // A release game is run and ended, and nothing of it is read.
                if !self.run.traced.recorded {
                    if self.run.running() {
                        self.status = "A release build is not debugged";
                    }
                } else if let Some(worker) = self.run.worker.as_ref().filter(|_| self.run.running())
                {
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
            Msg::InstanceOf(game, instance) => {
                let select = if game == self.run.number {
                    Task::none()
                } else {
                    self.select_game(game)
                };
                // A game that is no more is not selected, and nothing changes.
                if game != self.run.number {
                    return select;
                }
                Task::batch([select, self.run_message(Msg::Instance(Some(instance)))])
            }
            Msg::Unclosed(why) => {
                self.status = "A game could not be ended cleanly · see Output";
                self.said(&["The debugger could not end a game: ", &why].concat());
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
            Msg::Event(token, event) => self.heard_of(token, *event),
            Msg::Printed(token, printed) => {
                self.for_session(token, |studio| {
                    let held = studio.run.waited.take();
                    if let Some(status) = held.filter(|_| studio.status == PREPARING) {
                        studio.status = status;
                    }
                    studio.printed(printed);
                });
                Task::none()
            }
            Msg::Passed(token, passage) => {
                self.for_session(token, |studio| studio.lit_by(&passage));
                Task::none()
            }
            Msg::Fade(fade) => {
                self.prefs.fade = fade;
                self.run.lit.set_fade(fade.duration());
                self.store_preferences();
                Task::none()
            }
            Msg::View(view) => self.show_debugger(view),
            Msg::Traced(token) => {
                self.traced_of(token);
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
            Msg::Inspect(node) => {
                self.run.traced.choice = node;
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
                // With several games, what the others said stays.
                let text = if self.run.several() {
                    self.run.told = true;
                    ["Game ", &self.run.number.to_string(), " · ", &text].concat()
                } else {
                    self.build.lines.clear();
                    text
                };
                self.build.lines.push(Line {
                    level: Level::Error,
                    text,
                    target: None,
                });
                Task::none()
            }
        }
    }
}
