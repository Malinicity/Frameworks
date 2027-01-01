//! Compiling and building the document in front.
//!
//! A request is taken whole: what the documents say, and for a build the
//! engine, the profile and where the result goes. The work runs away from the
//! interface and its answer is accepted only while the request is still the
//! one that would be made now. Both report in the Output listing, whose lines
//! lead to the node that produced what they describe.

use super::workspace::Workspace;
use super::{Message, Studio};
use builder::{CommitGate, Level, Profile};
use compiler::Generated;
use iced::Task;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

mod admit;
mod answer;
mod compile;
mod destined;
mod diagnostics;
mod export;
mod filter;
mod machine;
mod notes;
mod place;
pub(super) mod project;
mod publish;
mod release;
mod request;
mod target;
mod timing;
pub(in crate::studio) mod tools;
pub(in crate::studio) use timing::{End, Timed};
mod worker;

pub(in crate::studio) use compile::Documents;
pub use export::{Event, Form};
pub use filter::Group;
pub(in crate::studio) use filter::{Filter, listed};
pub(crate) use notes::missing;
pub(in crate::studio) use place::{node as node_place, part_named};
pub use publish::{Library, Outcome};
pub(crate) use release::{Consent, Made, Making, listed as listed_changes, told};
pub use request::{Request, Source};
pub use target::Target;
pub(super) use target::target_of;
pub use worker::Finished;

pub(in crate::studio) use request::Destination;
use request::Settings;
use worker::{Committal, Installation};
pub(in crate::studio) use worker::{Work, spawn};

#[derive(Clone, Debug)]
pub enum Msg {
    Compile,
    Build,
    Cancel,
    Profile,
    /// End the games of the run, build what the documents say now and run it.
    Rerun,
    File(usize),
    /// List the lines of these levels in the output, or leave them out.
    Show(Group),
    /// The same of the findings in Diagnostics, which has switches of its own.
    ShowFinding(Group),
    /// Show what a line of output, or a stop of the game, points at.
    Goto(Target),
    JumpToErrors,
    /// What the compiler and Cargo made of the request with this token.
    Done(u64, Box<Finished>),
    /// Whether its library became the active one.
    Committed(u64, Result<(), String>),
    /// Where it was installed to be run.
    Installed(u64, Result<Outcome, String>),
    /// The scenes may be changed as shown, or the project keeps what it has.
    Migrate(bool),
    /// The game of the project, packaged.
    Export(Event),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Progress {
    Idle,
    Compiled,
    Refused,
    Built(u64),
    Uninstalled,
    /// Built, and the author kept what the project had.
    Declined,
    Failed,
    Canceled,
    /// What was asked stopped being what would be asked now.
    Superseded,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub(crate) level: Level,
    pub(crate) text: String,
    pub(crate) target: Option<Target>,
}

/// What an admitted build left: the library and what it was made from.
#[derive(Clone, Debug)]
pub struct Product {
    pub(in crate::studio) source: Source,
    pub(in crate::studio) settings: Settings,
    pub(in crate::studio) generation: builder::Generation,
    pub(in crate::studio) crate_dir: PathBuf,
    /// The source this library was built from: the lines a debugger reports
    /// are read against it and against no other.
    pub(in crate::studio) generated: Arc<Generated>,
    /// The tools of the project, built with it.
    pub(in crate::studio) tools: tools::Kit,
    pub(in crate::studio) documents: Documents,
}

enum Stage {
    Working,
    Committing(Box<Product>),
    Installing,
}

/// The one request in progress.
struct Job {
    request: Request,
    cancel: Arc<AtomicBool>,
    gate: Arc<CommitGate>,
    canceled: bool,
    superseded: bool,
    stage: Stage,
    /// When the current stage began.
    since: Instant,
}

impl Job {
    /// Ask the work to stop, unless its activation was already decided.
    fn interrupt(&mut self) -> bool {
        let won = self.gate.cancel();
        if won {
            self.cancel.store(true, Ordering::Release);
        }
        won
    }
}

/// How many errors and warnings `lines` hold, as the window and the command
/// line both say it. Nothing where there is neither.
pub(in crate::studio) fn summary(lines: &[Line]) -> Option<String> {
    let kinds = [(Level::Error, "error"), (Level::Warning, "warning")];
    let counted = kinds.into_iter().filter_map(|(level, word)| {
        let held = lines.iter().filter(|line| line.level == level).count();
        let many = if held == 1 { "" } else { "s" };
        (held > 0).then(|| [&held.to_string(), " ", word, many].concat())
    });
    let told: Vec<_> = counted.collect();
    (!told.is_empty()).then(|| told.join(" · "))
}

/// What the answer of a worker leads to.
pub(in crate::studio) enum Next {
    Nothing,
    Commit(Committal),
    Install(Installation),
    Launch(Arc<Library>),
    /// To the first error, as the user asked of a compilation that fails.
    Jump(Target),
}

pub struct State {
    profile: Profile,
    progress: Progress,
    job: Option<Job>,
    /// What stops the export in progress.
    exporting: Option<Arc<AtomicBool>>,
    deferred: Option<Box<Msg>>,
    /// What to show once its document is open.
    awaited: Option<Target>,
    /// The documents the last request read from their files.
    closed: Vec<project::Closed>,
    pub(in crate::studio) generated: Option<Arc<Generated>>,
    /// What `generated` was made from.
    compiled: Option<Source>,
    /// The newest admitted build, whatever document it came from.
    pub(in crate::studio) product: Option<Product>,
    pub(in crate::studio) file: usize,
    pub(in crate::studio) lines: Vec<Line>,
    pub(in crate::studio) filter: Filter,
    pub(in crate::studio) finding_filter: Filter,
    /// Where generations are kept, when there is a state folder.
    pub(in crate::studio) store: Option<PathBuf>,
    token: u64,
    /// Counts changes of profile and preferences.
    pub(in crate::studio) epoch: u64,
    /// Where the durations of the stages go, when they are asked for.
    pub(in crate::studio) timings: timing::Timings,
}

impl State {
    pub(super) fn new() -> Self {
        Self {
            profile: Profile::Debug,
            progress: Progress::Idle,
            job: None,
            exporting: None,
            deferred: None,
            awaited: None,
            closed: Vec::new(),
            generated: None,
            compiled: None,
            product: None,
            file: 0,
            lines: Vec::new(),
            filter: Filter::default(),
            finding_filter: Filter::default(),
            store: store_root(),
            token: 0,
            epoch: 0,
            timings: timing::Timings::from_environment(),
        }
    }

    pub(in crate::studio) const fn profile(&self) -> Profile {
        self.profile
    }

    /// Whether the last generated source is of other documents than these are now.
    pub(in crate::studio) fn generated_stale(&self, workspace: &Workspace) -> bool {
        let compiled = self.compiled.as_ref();
        !compiled.is_some_and(|source| workspace.matches(source))
    }

    pub(in crate::studio) const fn profile_text(&self) -> &'static str {
        match self.profile {
            Profile::Debug => "Profile: Debug",
            Profile::Release => "Profile: Release",
        }
    }

    pub(in crate::studio) const fn profile_label(&self) -> &'static str {
        match self.profile {
            Profile::Debug => "Debug",
            Profile::Release => "Release",
        }
    }

    /// Hold the reply of the stage in progress until the dialog is closed;
    /// the token of its request when it was held.
    pub(super) fn defer(&mut self, reply: Msg) -> Option<u64> {
        let job = self.job.as_ref()?;
        let token = match (&job.stage, &reply) {
            (Stage::Working, Msg::Done(t, _))
            | (Stage::Committing(_), Msg::Committed(t, _))
            | (Stage::Installing, Msg::Installed(t, _)) => *t,
            _ => return None,
        };
        if token != job.request.token || self.deferred.is_some() {
            return None;
        }
        self.deferred = Some(Box::new(reply));
        Some(token)
    }

    pub(super) fn resume_reply(&mut self) -> Option<Msg> {
        self.deferred.take().map(|reply| *reply)
    }

    /// The token of the newest admitted request.
    pub(in crate::studio) const fn request(&self) -> u64 {
        self.token
    }

    pub(in crate::studio) fn building(&self) -> bool {
        self.job.is_some() || self.exporting.is_some()
    }

    /// Whether a library is being activated or installed: nothing it was made
    /// from, and nothing it depends on, may change until that is over.
    pub(in crate::studio) fn holding(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| !matches!(job.stage, Stage::Working))
    }
}

/// The store of built libraries, beside the recovery folder.
pub(in crate::studio) fn store_root() -> Option<PathBuf> {
    let recovery = crate::storage::draft::directory()?;
    Some(recovery.parent()?.join("build"))
}

#[cfg(test)]
pub(crate) mod tests;

impl Studio {
    /// What the build state is, for every place that shows it.
    pub(in crate::studio) fn build_label(&self) -> &'static str {
        if let Some(job) = &self.build.job {
            return match job.stage {
                Stage::Working if job.request.settings.is_none() => "Compiling…",
                Stage::Working => "Building…",
                Stage::Committing(_) => "Activating…",
                Stage::Installing => "Installing…",
            };
        }
        if self.build.exporting.is_some() {
            return "Exporting…";
        }
        let compiled = self.build.compiled.as_ref();
        let warned = self
            .build
            .lines
            .iter()
            .any(|line| line.level == Level::Warning);
        match self.build.progress {
            Progress::Idle => "Not compiled",
            Progress::Refused => "Refused",
            Progress::Canceled => "Build canceled",
            Progress::Superseded => "Superseded",
            Progress::Failed => "Build failed",
            Progress::Uninstalled => "Built · installation failed",
            Progress::Declined => "Built · not installed",
            Progress::Compiled if compiled.is_some_and(|source| self.workspace.matches(source)) => {
                if warned {
                    "Compiled with warnings"
                } else {
                    "Compiled"
                }
            }
            Progress::Built(_) if self.product_current() && warned => "Built with warnings",
            Progress::Built(_) if self.product_current() => "Built",
            Progress::Compiled | Progress::Built(_) => "Stale",
        }
    }

    /// Whether the admitted library is what a build would make now.
    fn product_current(&self) -> bool {
        self.build.product.as_ref().is_some_and(|product| {
            let (engine, project) = &product.settings.chosen;
            self.workspace.matches(&product.source)
                && product.settings.profile == self.build.profile
                && *engine == self.prefs.engine
                && project.as_deref() == self.project_path()
        })
    }

    fn matches_request(&self, request: &Request) -> bool {
        self.workspace.matches(&request.source)
            && (request.settings.is_none() || request.epoch == self.build.epoch)
    }

    /// Run after every message: a request that stopped being current stays so
    /// even if what changed is changed back.
    pub(super) fn watch_request(&mut self) {
        // Nothing is watched while no graph is in front.
        if self.confined() {
            return;
        }
        let outdated = self
            .build
            .job
            .as_ref()
            .is_some_and(|job| !job.superseded && !self.matches_request(&job.request));
        if outdated && let Some(job) = &mut self.build.job {
            job.superseded = true;
            job.interrupt();
        }
    }

    fn cancel_build(&mut self) {
        self.run.give_up();
        if let Some(cancel) = &self.build.exporting {
            cancel.store(true, Ordering::Release);
        }
        if let Some(job) = &mut self.build.job
            && job.interrupt()
        {
            job.canceled = true;
        }
    }

    pub(super) fn build_message(&mut self, message: Msg) -> Task<Message> {
        let next = match message {
            Msg::Compile => return self.start(false),
            Msg::Build => return self.build_front(),
            Msg::Cancel => {
                self.cancel_build();
                Next::Nothing
            }
            Msg::Profile => {
                self.build.profile = match self.build.profile {
                    Profile::Debug => Profile::Release,
                    Profile::Release => Profile::Debug,
                };
                self.build.epoch = self.build.epoch.wrapping_add(1);
                Next::Nothing
            }
            Msg::Rerun => return self.run_again(),
            Msg::File(index) => {
                self.build.file = index;
                Next::Nothing
            }
            Msg::Show(group) => {
                self.build.filter.toggle(group);
                Next::Nothing
            }
            Msg::ShowFinding(group) => {
                self.build.finding_filter.toggle(group);
                Next::Nothing
            }
            Msg::Goto(target) => return self.goto(target),
            Msg::JumpToErrors => {
                self.prefs.jump_to_errors = !self.prefs.jump_to_errors;
                self.status = if self.prefs.jump_to_errors {
                    "Jump to Error Node on"
                } else {
                    "Jump to Error Node off"
                };
                self.store_preferences();
                Next::Nothing
            }
            Msg::Done(token, finished) => self.conclude(token, *finished),
            Msg::Committed(token, result) => self.committed(token, result),
            Msg::Installed(token, result) => self.installed(token, result),
            Msg::Migrate(allowed) => self.migrate(allowed),
            Msg::Export(event) => return self.export_message(event),
        };
        match next {
            Next::Nothing => Task::none(),
            Next::Jump(target) => {
                // The jump is part of the answer: what it said stays.
                let told = self.status;
                let task = self.goto(target);
                self.status = told;
                task
            }
            Next::Commit(committal) => committal.spawn(),
            Next::Install(installation) => installation.spawn(),
            Next::Launch(library) => self.launch_run(library),
        }
    }
}
