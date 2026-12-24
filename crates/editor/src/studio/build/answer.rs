//! What the answers of the workers lead to: accept, activate, install, run.

use super::publish::Assets;
use super::request::{Decision, Destination, decide};
use super::timing::{End, Timed};
use super::tools::Kit;
use super::worker::{Candidate, Committal, Installation};
use super::{Documents, Finished, Job, Level, Line, Next, Outcome, Product, Progress};
use super::{Source, Stage};
use crate::studio::Studio;
use crate::studio::authoring::Blocked;
use crate::studio::files::Dialog;
use crate::studio::run::project::Game;
use builder::Migration;
use compiler::Generated;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

/// What an accepted answer made: the source, the library and what goes with it.
type Made = (Option<Arc<Generated>>, Option<Candidate>, (Kit, Documents));

impl Studio {
    /// Accept or refuse what the compiler and Cargo made of a request.
    pub(in crate::studio) fn conclude(&mut self, token: u64, finished: Finished) -> Next {
        let Some(job) = self
            .build
            .job
            .as_ref()
            .filter(|job| matches!(job.stage, Stage::Working))
        else {
            return Next::Nothing;
        };
        let success = match job.request.settings {
            None => finished.generated.is_some(),
            Some(_) => finished.candidate.is_some(),
        };
        let decision = decide(
            Some(job.request.token),
            token,
            job.canceled || (finished.canceled && !job.superseded),
            !job.superseded && self.matches_request(&job.request),
            success,
        );
        if decision == Decision::Ignore {
            return Next::Nothing;
        }
        let Some(job) = self.build.job.take() else {
            return Next::Nothing;
        };
        self.note_stage(token, Timed::Work, Some(job.since.elapsed()));
        let build = finished.spent.build;
        self.note_stage(token, Timed::Compile, finished.spent.compile);
        self.note_stage(token, Timed::Prepare, build.map(|spent| spent.prepare));
        self.note_stage(token, Timed::Cargo, build.and_then(|spent| spent.cargo));
        self.note_stage(token, Timed::Proof, build.and_then(|spent| spent.proof));
        self.build.lines = finished.lines;
        // Only an answer that counts says whether the machine stops it.
        if decision == Decision::Failed
            && let Some(settings) = &job.request.settings
        {
            self.authoring.lacked(&finished.lacks);
            self.authoring.blocked =
                (!finished.lacks.is_empty()).then_some(match settings.destination {
                    Destination::Run(_) => Blocked::Run,
                    Destination::BuildOnly | Destination::Install(_) => Blocked::Build,
                });
        }
        let mut job = job;
        self.build.closed.clone_from(&finished.closed);
        job.request.source.read(finished.closed);
        if finished.elsewhere {
            self.send_elsewhere(&mut job);
        }
        let (progress, status, ended) = match decision {
            Decision::Accept => {
                let built = (finished.tools, finished.documents);
                let made = (finished.generated, finished.candidate, built);
                return self.accept(job, made);
            }
            Decision::Canceled => (
                Progress::Canceled,
                "Build canceled · the last good generation is unchanged",
                End::Canceled,
            ),
            Decision::Failed if finished.refused => {
                self.build.generated = None;
                (
                    Progress::Refused,
                    "The document was refused by the compiler · see Output",
                    End::Refused,
                )
            }
            Decision::Failed => {
                if let Some(generated) = finished.generated {
                    self.build.generated = Some(generated);
                    self.build.compiled = Some(job.request.source);
                }
                (
                    Progress::Failed,
                    "Build failed · see Output; the last good generation is unchanged",
                    End::Failed,
                )
            }
            Decision::Superseded | Decision::Ignore => (
                Progress::Superseded,
                "What was asked changed while it was building · the result was not kept",
                End::Superseded,
            ),
        };
        self.build.progress = progress;
        self.status = status;
        self.run.give_up();
        self.note_end(token, ended);
        self.led_to(ended)
    }

    /// Where an answer that is not kept leads: to the first error of a
    /// compilation that fails, when the user asked for that.
    fn led_to(&self, ended: End) -> Next {
        let failed = matches!(ended, End::Refused | End::Failed);
        let errors = self
            .build
            .lines
            .iter()
            .filter(|line| line.level == Level::Error);
        let first = { errors }.find_map(|line| line.target);
        match first.filter(|_| failed && self.prefs.jump_to_errors) {
            Some(target) => Next::Jump(target),
            None => Next::Nothing,
        }
    }

    /// Run in the project of the editor what is not part of the chosen one:
    /// installing it there would replace the library its scenes use.
    fn send_elsewhere(&mut self, job: &mut Job) {
        let Some(settings) = &mut job.request.settings else {
            return;
        };
        let state = self
            .build
            .store
            .as_deref()
            .and_then(std::path::Path::parent);
        let why = match (&mut settings.destination, state) {
            (Destination::Run(game), Some(state)) if !matches!(game, Game::Preview(_)) => {
                *game = Game::Sandbox(state.join("sandbox"));
                "This document is not saved in the project chosen in Preferences, which has documents of its own. It runs alone."
            }
            (Destination::Install(_), _) => {
                settings.destination = Destination::BuildOnly;
                "This document is not saved in the project chosen in Preferences, which has documents of its own. It was not installed there."
            }
            _ => return,
        };
        self.build.lines.push(Line {
            level: Level::Note,
            text: String::from(why),
            target: None,
        });
    }

    fn open_paths(&self, source: &Source) -> Vec<std::path::PathBuf> {
        let open = source.keys().filter_map(|key| self.workspace.get(key));
        let paths = open.filter_map(|document| document.path());
        paths.map(std::path::Path::to_path_buf).collect()
    }

    fn accept(&mut self, mut job: Job, (generated, candidate, (tools, documents)): Made) -> Next {
        let Some(generated) = generated else {
            return Next::Nothing;
        };
        if job.request.settings.is_some() {
            self.authoring.blocked = None;
        }
        self.build.generated = Some(Arc::clone(&generated));
        self.build.compiled = Some(job.request.source.clone());
        let (Some(settings), Some(candidate), Some(root)) = (
            job.request.settings.clone(),
            candidate,
            self.build.store.clone(),
        ) else {
            self.build.progress = Progress::Compiled;
            self.status = "Compiled · generated source is in Generated Rust";
            self.note_end(job.request.token, End::Compiled);
            return Next::Nothing;
        };
        let committal = Committal {
            token: job.request.token,
            root,
            engine: settings.engine.clone(),
            generation: candidate.generation.clone(),
            open: self.open_paths(&job.request.source),
            source: job.request.source.clone(),
            warrant: self.warrant(),
            cancel: Arc::clone(&job.cancel),
            gate: Arc::clone(&job.gate),
        };
        job.stage = Stage::Committing(Box::new(Product {
            source: job.request.source.clone(),
            settings,
            generation: candidate.generation,
            crate_dir: candidate.crate_dir,
            generated,
            tools,
            documents,
        }));
        job.since = Instant::now();
        self.build.job = Some(job);
        self.status = "Activating the built library…";
        Next::Commit(committal)
    }

    pub(in crate::studio) fn committed(&mut self, token: u64, result: Result<(), String>) -> Next {
        let waiting =
            |job: &Job| job.request.token == token && matches!(job.stage, Stage::Committing(_));
        if !self.build.job.as_ref().is_some_and(waiting) {
            return Next::Nothing;
        }
        let Some(mut job) = self.build.job.take() else {
            return Next::Nothing;
        };
        let Stage::Committing(product) = std::mem::replace(&mut job.stage, Stage::Installing)
        else {
            return Next::Nothing;
        };
        self.note_stage(token, Timed::Activate, Some(job.since.elapsed()));
        job.since = Instant::now();
        if let Err(why) = result {
            let (progress, status, ended) = if job.canceled {
                (
                    Progress::Canceled,
                    "Build canceled · the last good generation is unchanged",
                    End::Canceled,
                )
            } else if job.superseded {
                (
                    Progress::Superseded,
                    "What was asked changed while it was building · the result was not kept",
                    End::Superseded,
                )
            } else {
                self.build.lines.push(Line {
                    level: Level::Error,
                    text: why,
                    target: None,
                });
                (
                    Progress::Failed,
                    "The library could not be activated · see Output",
                    End::Failed,
                )
            };
            self.build.progress = progress;
            self.status = status;
            self.run.give_up();
            self.note_end(token, ended);
            return Next::Nothing;
        }
        self.build.progress = Progress::Built(product.generation.number());
        self.status = "Built · the library is a new generation";
        let game = match &product.settings.destination {
            Destination::Run(game) => self.run.waiting().then(|| game.clone()),
            Destination::Install(game) => Some(game.clone()),
            Destination::BuildOnly => None,
        };
        let generation = product.generation.clone();
        let still = !job.superseded && self.matches_request(&job.request);
        let mut product = *product;
        // A build that no longer answers is kept in the store and runs no tool.
        product.tools = product.tools.admitted(still);
        self.build.product = Some(product);
        match game.filter(|_| still) {
            Some(game) => {
                self.build.job = Some(job);
                self.installation(token, game, (generation, None))
            }
            None => {
                self.run.give_up();
                self.note_end(token, End::Built);
                Next::Nothing
            }
        }
    }

    fn installation(
        &self,
        token: u64,
        game: Game,
        (generation, allowed): (builder::Generation, Option<Arc<Migration>>),
    ) -> Next {
        let state = self.build.store.as_deref().and_then(Path::parent);
        let (Some(state), Some(product)) = (state, &self.build.product) else {
            return Next::Nothing;
        };
        let assets = match game {
            Game::Preview(_) => Assets {
                engine: product.settings.engine.clone(),
                project: self.project_folder().map(|held| held.path().to_path_buf()),
                files: self.preview_files(&product.generated),
            },
            Game::Own(_) | Game::Sandbox(_) => Assets::default(),
        };
        Next::Install(Installation {
            token,
            game,
            generation,
            generated: Arc::clone(&product.generated),
            state: state.to_path_buf(),
            allowed,
            assets,
            warrant: self.warrant(),
        })
    }

    /// What its author said about the scenes a new library would break.
    pub(in crate::studio) fn migrate(&mut self, allowed: bool) -> Next {
        let Some(Dialog::Migrate(made)) = self.files.dialog.take() else {
            return Next::Nothing;
        };
        let waiting = |job: &&Job| matches!(job.stage, Stage::Installing);
        let Some(token) = self
            .build
            .job
            .as_ref()
            .filter(waiting)
            .map(|job| job.request.token)
        else {
            return Next::Nothing;
        };
        let product = self.build.product.as_ref();
        let held = product.map(|held| (held.settings.destination.clone(), held.generation.clone()));
        if let Some((Destination::Run(game) | Destination::Install(game), generation)) =
            held.filter(|_| allowed && !made.blocked())
        {
            return self.installation(token, game, (generation, Some(made)));
        }
        self.build.job = None;
        self.run.give_up();
        self.build.progress = Progress::Declined;
        self.status = "Built · your project keeps the library and the scenes it had";
        self.note_end(token, End::Uninstalled);
        Next::Nothing
    }

    pub(in crate::studio) fn installed(
        &mut self,
        token: u64,
        result: Result<Outcome, String>,
    ) -> Next {
        let waiting =
            |job: &Job| job.request.token == token && matches!(job.stage, Stage::Installing);
        if !self.build.job.as_ref().is_some_and(waiting) {
            return Next::Nothing;
        }
        if let Ok(Outcome::Asks(made)) = result {
            self.status = "Scenes of your project use something that changed";
            self.files.ask(Dialog::Migrate(made));
            return Next::Nothing;
        }
        let Some(job) = self.build.job.take() else {
            return Next::Nothing;
        };
        self.note_stage(token, Timed::Install, Some(job.since.elapsed()));
        let result = result.map(|outcome| match outcome {
            Outcome::Ready(library, notes) => {
                self.build.lines.extend(notes.into_iter().map(|text| Line {
                    level: Level::Note,
                    text,
                    target: None,
                }));
                Some(library)
            }
            Outcome::Asks(_) => None,
        });
        match result {
            Err(why) => {
                self.build.progress = Progress::Uninstalled;
                self.status = "Built · installation failed · see Output";
                self.build.lines.push(Line {
                    level: Level::Error,
                    text: why,
                    target: None,
                });
                self.run.give_up();
                self.note_end(token, End::Uninstalled);
                Next::Nothing
            }
            Ok(Some(library)) if self.run.waiting() && self.matches_request(&job.request) => {
                Next::Launch(library)
            }
            Ok(_) if job.request.installs() => {
                self.run.give_up();
                self.status = "Built · your project has the new library";
                self.note_end(token, End::Built);
                Next::Nothing
            }
            Ok(_) => {
                self.run.give_up();
                self.status = "Built · the game was not started";
                self.note_end(token, End::NotStarted);
                Next::Nothing
            }
        }
    }
}
