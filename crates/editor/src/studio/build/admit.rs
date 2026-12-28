//! Taking a request: everything it depends on is resolved and copied here, once.

use super::compile::{Asked, Open};
use super::destined::Destined;
use super::request::{Destination, Request, Settings};
use super::timing::Timed;
use super::worker::{self, Native};
use super::{Finished, Job, Level, Line, Msg, Progress, Stage, Work};
use crate::studio::run::project;
use crate::studio::trust::SAFE_MODE;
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
        // A game is not run over files Godot has not imported.
        let runs = native && self.run.waiting() && self.run.previewing().is_none();
        if runs && self.import_pending() {
            self.run.give_up();
            self.status = crate::studio::resource_tools::UNIMPORTED;
            return Task::none();
        }
        if native && self.stranger().is_some() {
            // A run that was waiting is given up, not kept for the grant.
            self.run.give_up();
            self.status = SAFE_MODE;
            return Task::none();
        }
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
        let state = root.parent().ok_or("There is no state folder to run in")?;
        let chosen = (
            self.prefs.engine.clone(),
            self.project_path().map(std::path::Path::to_path_buf),
        );
        // A preview asks nothing of the project: not even that it can run.
        if self.run.waiting() && self.run.previewing().is_some() {
            let dir = project::preview_dir(state, self.build.token.saturating_add(1))?;
            let dir = std::path::absolute(dir).map_err(|error| error.to_string())?;
            return Ok(Settings {
                profile: self.build.profile,
                engine,
                destination: Destination::Run(project::Game::Preview(dir)),
                chosen,
            });
        }
        let named = chosen.1.as_ref().map(|path| path.as_os_str().to_owned());
        let game = project::game_of(named, state.join("sandbox"))?;
        let dir = std::path::absolute(game.dir()).map_err(|error| error.to_string())?;
        let destination = match game {
            game if self.run.waiting() => match game.lacks() {
                Some(why) => return Err(String::from(why)),
                None => Destination::Run(game.at(dir)),
            },
            project::Game::Own(_) => Destination::Install(game.at(dir)),
            project::Game::Sandbox(_) | project::Game::Preview(_) => Destination::BuildOnly,
        };
        Ok(Settings {
            profile: self.build.profile,
            engine,
            destination,
            chosen,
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
        let folder = self.project_folder();
        self.refresh_borrowed(folder.as_ref());
        let Some(source) = self.workspace.source(folder.as_ref()) else {
            let why = "Two open documents have the identity of one that is imported";
            self.refuse_request(String::from(why));
            return None;
        };
        let open: Result<Vec<Open>, &'static str> = source
            .keys()
            .map(|key| {
                let held = self.workspace.get(key).ok_or("The document is not open")?;
                let data = held.authoring().snapshot();
                Ok(Open {
                    key,
                    path: held.path().map(std::path::Path::to_path_buf),
                    name: held.name().to_owned(),
                    data: data.map_err(|error| error.message())?,
                })
            })
            .collect();
        let asked = match open {
            Ok(open) => Asked {
                root: source.root(),
                open,
                whole: source.folder().is_some(),
                folder,
                reference: self.reference.shared(),
            },
            Err(why) => {
                self.refuse_request(String::from(why));
                return None;
            }
        };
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
        // A native build of the project in use asks again where it runs.
        let warrant = native.as_ref().and_then(|_| self.warrant());
        // What installs into the project or runs it has to be its documents.
        let destined = settings.as_ref();
        let destined = destined.and_then(|held| Destined::of(&held.destination, &source));
        let work = Work {
            token,
            asked,
            native,
            warrant,
            destined,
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
