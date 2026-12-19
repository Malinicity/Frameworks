//! Taking a request: everything it depends on is resolved and copied here, once.

use super::request::{Destination, Request, Settings};
use super::timing::Timed;
use super::worker::{self, Native};
use super::{Finished, Job, Level, Line, Msg, Progress, Stage, Work};
use crate::studio::run::project;
use crate::studio::{DockTab, Message, Studio};
use builder::CommitGate;
use iced::Task;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

impl Studio {
    pub(in crate::studio) fn build_front(&mut self) -> Task<Message> {
        self.start(true)
    }

    pub(super) fn start(&mut self, native: bool) -> Task<Message> {
        let Some(work) = self.admit(native) else {
            return Task::none();
        };
        let token = work.token();
        worker::spawn(
            move || work.run(),
            move |answer| {
                let finished = match answer {
                    Ok(finished) => finished,
                    Err(lost) => Finished::failed(lost.to_owned(), None),
                };
                Message::Build(Msg::Done(token, Box::new(finished)))
            },
        )
    }

    /// The engine, the profile and the destination of a build asked now.
    fn settings_now(&self, root: &std::path::Path) -> Result<Settings, String> {
        let engine = project::engine(self.prefs.engine.as_deref()).map_err(String::from)?;
        let engine = std::path::absolute(engine).map_err(|error| error.to_string())?;
        let destination = if self.run.waiting() {
            let state = root.parent().ok_or("There is no state folder to run in")?;
            let game = project::game(self.prefs.project.as_deref(), state.join("sandbox"))?;
            let dir = std::path::absolute(game.dir()).map_err(|error| error.to_string())?;
            Destination::Run(game.at(dir))
        } else {
            Destination::BuildOnly
        };
        Ok(Settings {
            profile: self.build.profile,
            engine,
            destination,
            chosen: (self.prefs.engine.clone(), self.prefs.project.clone()),
        })
    }

    fn refuse_request(&mut self, text: String) {
        self.build.progress = Progress::Failed;
        self.build.lines = vec![Line {
            level: Level::Error,
            text,
            target: None,
        }];
        self.run.give_up();
        self.status = "The request could not be made · see Output";
    }

    /// Take a request and the work it needs; `None` when there is none to do.
    pub(in crate::studio) fn admit(&mut self, native: bool) -> Option<Work> {
        let started = Instant::now();
        if self.build.building() {
            self.status = "A build is running · wait until it is done";
            return None;
        }
        if native && self.authoring.holds_builds() {
            self.run.give_up();
            self.status = "The authoring environment is being set up · build when it is done";
            return None;
        }
        self.dock = DockTab::Output;
        let (settings, native) = if native {
            let Some(root) = self.build.store.clone() else {
                self.refuse_request(String::from("No state folder to build in"));
                return None;
            };
            let settings = match self.settings_now(&root) {
                Ok(settings) => settings,
                Err(why) => {
                    self.refuse_request(why);
                    return None;
                }
            };
            let work = Native {
                root,
                profile: settings.profile,
                engine: settings.engine.clone(),
            };
            (Some(settings), Some(work))
        } else {
            (None, None)
        };
        let Some(source) = self.workspace.source() else {
            let why = "Two open documents have the identity of one that is imported";
            self.refuse_request(String::from(why));
            return None;
        };
        let mut documents = Vec::new();
        for key in source.keys() {
            let taken = self
                .workspace
                .get(key)
                .map(|document| document.authoring().snapshot());
            match taken {
                Some(Ok(data)) => documents.push((key, data)),
                Some(Err(error)) => {
                    self.refuse_request(error.message().to_owned());
                    return None;
                }
                None => {
                    self.refuse_request(String::from("The document is not open"));
                    return None;
                }
            }
        }
        let Some(token) = self.build.token.checked_add(1) else {
            self.refuse_request(String::from("No more requests can be numbered"));
            return None;
        };
        self.build.token = token;
        self.build.file = 0;
        self.status = if native.is_some() {
            "Building the native library…"
        } else {
            "Compiling…"
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let work = Work {
            token,
            root: source.root(),
            documents,
            native,
            cancel: Arc::clone(&cancel),
        };
        self.build.job = Some(Job {
            request: Request {
                token,
                source,
                settings,
                epoch: self.build.epoch,
            },
            cancel,
            gate: Arc::new(CommitGate::default()),
            canceled: false,
            superseded: false,
            stage: Stage::Working,
            since: Instant::now(),
        });
        self.note_stage(token, Timed::Capture, Some(started.elapsed()));
        Some(work)
    }
}
