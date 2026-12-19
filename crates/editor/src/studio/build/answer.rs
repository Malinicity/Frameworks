//! What the answers of the workers lead to: accept, activate, install, run.

use super::request::{Decision, Destination, decide};
use super::timing::{End, Timed};
use super::worker::{Candidate, Committal, Installation};
use super::{Finished, Job, Level, Line, Next, Product, Progress, Stage};
use crate::studio::Studio;
use crate::studio::authoring::Blocked;
use compiler::Generated;
use std::sync::Arc;
use std::time::Instant;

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
                    Destination::BuildOnly => Blocked::Build,
                });
        }
        let (progress, status, ended) = match decision {
            Decision::Accept => return self.accept(job, finished.generated, finished.candidate),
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
        Next::Nothing
    }

    fn accept(
        &mut self,
        mut job: Job,
        generated: Option<Arc<Generated>>,
        candidate: Option<Candidate>,
    ) -> Next {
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
            cancel: Arc::clone(&job.cancel),
            gate: Arc::clone(&job.gate),
        };
        job.stage = Stage::Committing(Box::new(Product {
            source: job.request.source.clone(),
            settings,
            generation: candidate.generation,
            crate_dir: candidate.crate_dir,
            generated,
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
            Destination::Run(game) => Some(game.clone()),
            Destination::BuildOnly => None,
        };
        let generation = product.generation.clone();
        self.build.product = Some(*product);
        let still = !job.superseded && self.matches_request(&job.request);
        match game.filter(|_| self.run.waiting() && still) {
            Some(game) => {
                self.build.job = Some(job);
                Next::Install(Installation {
                    token,
                    game,
                    generation,
                })
            }
            None => {
                self.run.give_up();
                self.note_end(token, End::Built);
                Next::Nothing
            }
        }
    }

    pub(in crate::studio) fn installed(
        &mut self,
        token: u64,
        result: Result<Arc<builder::Installed>, String>,
    ) -> Next {
        let waiting =
            |job: &Job| job.request.token == token && matches!(job.stage, Stage::Installing);
        if !self.build.job.as_ref().is_some_and(waiting) {
            return Next::Nothing;
        }
        let Some(job) = self.build.job.take() else {
            return Next::Nothing;
        };
        self.note_stage(token, Timed::Install, Some(job.since.elapsed()));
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
            Ok(library) if self.run.waiting() && self.matches_request(&job.request) => {
                Next::Launch(library)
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
