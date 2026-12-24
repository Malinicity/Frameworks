//! Starting the engine on the library that was just installed.

use super::report::Marks;
use super::sites::Sites;
use super::traced::Traced;
use super::worker::{Before, Command, Handle, Records};
use super::{Msg, PREPARING, project, tail};
use crate::graph::Lit;
use crate::studio::build::{Destination, End, Library, Line, Timed};
use crate::studio::trust::SAFE_MODE;
use crate::studio::{Message, Studio};
use builder::Level;
use debugger::Launch;
use iced::Task;
use iced::futures::channel::mpsc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

impl Studio {
    /// Run the build that was just installed as `library`.
    pub(in crate::studio) fn launch_run(&mut self, library: Arc<Library>) -> Task<Message> {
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
    fn start_session(&mut self, library: Arc<Library>) -> Result<Task<Message>, String> {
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
        self.run.generated = Some(Arc::clone(&product.generated));
        // Hit counts and log lines are of one run.
        self.run.rules = Arc::default();
        self.run.logged.clear();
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
        // The grant is of the root in use: it admits no other project, and a
        // session in Safe Mode starts no game.
        let warrant = self.admitted();
        let own = matches!(game, project::Game::Own(_));
        let ours = warrant.as_ref().is_some_and(|held| held.is_for(game.dir()));
        if self.stranger().is_some() || (own && !ours) {
            return Err(String::from(SAFE_MODE));
        }
        // The engine is not started on a project that holds scripts or plugins Frameworks does not run.
        if own {
            crate::storage::resource_tools::settled(&state, game.dir())?;
            builder::admit(game.dir(), &AtomicBool::new(false))?;
        }
        let mut arguments = vec!["--path".into(), game.dir().as_os_str().to_owned()];
        let preview = self.run.preview.take();
        // The class shown and the project it is shown in were asked together.
        match (game, &preview) {
            (project::Game::Preview(_), Some(class)) => {
                arguments.extend(["--".into(), class.into()]);
            }
            (project::Game::Preview(_), None) | (_, Some(_)) => {
                return Err(String::from(
                    "The preview asked is not the one that was built",
                ));
            }
            _ => {}
        }
        let launch = Launch {
            program: settings.engine.clone(),
            arguments,
            log: self.run.log.clone(),
            library: Some(library.installed.library().to_path_buf()),
            symbols: vec![symbols],
            pause: Arc::new(AtomicBool::new(false)),
        };
        let sites = Arc::clone(&self.run.sites);
        // The reader must not take what an earlier game left for this one.
        match std::fs::remove_file(&self.run.log) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(error.to_string());
            }
            _ => {}
        }
        let kept = library.scratch.as_ref().and_then(project::Scratch::watch);
        // A file Godot has not imported as it is now gives the game nothing.
        let unimported = matches!(game, project::Game::Own(_))
            && builder::import_due(game.dir(), &AtomicBool::new(false))
                .map_err(|error| error.to_string())?;
        let import = unimported.then(|| game.dir().to_path_buf());
        // A release build records nowhere it has been, no wait and no cost.
        let (heard, passed) = mpsc::channel(4);
        let (notice, noticed) = mpsc::channel(1);
        let (marks, changes) = std::sync::mpsc::channel();
        let given = debug.then(|| Marks::new(marks, points.clone()));
        let token = self.run.token + 1;
        let traced = Traced::new(token, debug);
        let records = debug.then(|| Records {
            heard,
            changes,
            feed: Arc::clone(&traced.feed),
            notice,
            rules: Arc::clone(&self.run.rules),
        });
        let before = Before { import, warrant };
        let mut worker = Handle::start(launch, points, sites, Some(library), before, records)
            .map_err(|error| error.to_string())?;
        worker.marks = given;
        self.run.traced = traced;
        let closed = product.source.unopened();
        let keys = product.source.keys();
        self.run.since.capture(&self.workspace, keys, closed);
        self.run.token = token;
        self.run.runs += 1;
        self.run.worker = Some(worker);
        self.run.built = Some(product.source.clone());
        self.run.stopped = None;
        self.run.waited = None;
        self.run.lit = Lit::new(self.prefs.fade.duration());
        let token = self.run.token;
        let lit = Task::run(passed, move |passage| {
            Message::Run(Msg::Passed(token, passage))
        });
        let traced = Task::run(noticed, move |()| Message::Run(Msg::Traced(token)));
        let follow = Task::batch([self.follow_log()?, lit, traced]);
        if preview.is_some() {
            self.status = "Showing what the class makes · see Output";
            let kept = match kept {
                Some(kept) => {
                    let told = Task::future(async { kept.await.ok() });
                    told.and_then(|dir| Task::done(Message::Run(Msg::Kept(dir))))
                }
                None => Task::none(),
            };
            return Ok(Task::batch([follow, kept, self.ask(Command::Resume)]));
        }
        let started = match (debug, game) {
            (false, _) => "Running a release build · breakpoints need a debug build",
            (true, project::Game::Preview(_)) => "Showing what the class makes · see Output",
            (true, project::Game::Own(_)) => "Running your project · its main scene was started",
            (true, project::Game::Sandbox(_)) => {
                "Running the sandbox · choose your project in File > Preferences to run it instead"
            }
        };
        self.run.waited = unimported.then_some(started);
        self.status = if unimported { PREPARING } else { started };
        Ok(Task::batch([follow, self.ask(Command::Resume)]))
    }

    /// Show what the game prints as it prints it.
    fn follow_log(&mut self) -> Result<Task<Message>, String> {
        self.run.live.clear();
        self.run.ended = Arc::default();
        let printed = tail::follow(self.run.log.clone(), Arc::clone(&self.run.ended))
            .map_err(|error| error.to_string())?;
        let token = self.run.token;
        Ok(Task::run(printed, move |printed| {
            Message::Run(Msg::Printed(token, printed))
        }))
    }
}
