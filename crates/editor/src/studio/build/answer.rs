//! What the answers of the workers lead to: accept, activate, install, run.

use super::request::{Decision, Destination, decide};
use super::worker::{Candidate, Committal, Installation};
use super::{Finished, Job, Level, Line, Next, Product, Progress, Stage};
use crate::studio::Studio;
use compiler::Generated;
use std::path::PathBuf;
use std::sync::Arc;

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
        self.build.lines = finished.lines;
        let (progress, status) = match decision {
            Decision::Accept => return self.accept(job, finished.generated, finished.candidate),
            Decision::Canceled => (
                Progress::Canceled,
                "Build canceled · the last good generation is unchanged",
            ),
            Decision::Failed if finished.refused => {
                self.build.generated = None;
                (
                    Progress::Refused,
                    "The document was refused by the compiler · see Output",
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
                )
            }
            Decision::Superseded | Decision::Ignore => (
                Progress::Superseded,
                "What was asked changed while it was building · the result was not kept",
            ),
        };
        self.build.progress = progress;
        self.status = status;
        self.run.give_up();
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
        self.build.generated = Some(Arc::clone(&generated));
        self.build.compiled = Some(job.request.source.clone());
        let (Some(settings), Some(candidate), Some(root)) = (
            job.request.settings.clone(),
            candidate,
            self.build.store.clone(),
        ) else {
            self.build.progress = Progress::Compiled;
            self.status = "Compiled · generated source is in Generated Rust";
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
        if let Err(why) = result {
            let (progress, status) = if job.canceled {
                (
                    Progress::Canceled,
                    "Build canceled · the last good generation is unchanged",
                )
            } else if job.superseded {
                (
                    Progress::Superseded,
                    "What was asked changed while it was building · the result was not kept",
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
                )
            };
            self.build.progress = progress;
            self.status = status;
            self.run.give_up();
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
                Next::Nothing
            }
        }
    }

    pub(in crate::studio) fn installed(
        &mut self,
        token: u64,
        result: Result<PathBuf, String>,
    ) -> Next {
        let waiting =
            |job: &Job| job.request.token == token && matches!(job.stage, Stage::Installing);
        if !self.build.job.as_ref().is_some_and(waiting) {
            return Next::Nothing;
        }
        let Some(job) = self.build.job.take() else {
            return Next::Nothing;
        };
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
                Next::Nothing
            }
            Ok(library) if self.run.waiting() && self.matches_request(&job.request) => {
                Next::Launch(library)
            }
            Ok(_) => {
                self.run.give_up();
                self.status = "Built · the game was not started";
                Next::Nothing
            }
        }
    }
}
