//! The work of a request, done away from the interface. Every piece owns what
//! it needs and answers with a value; none of them touches the studio.

use super::compile::{Asked, Documents, Part, warned};
use super::destined::Destined;
use super::place::placed_after;
use super::project::Closed;
use super::publish::{Assets, Outcome, Publication};
use super::tools::{ALONE, Kit};
use super::{Line, Msg, Source, Target, diagnostics};
use crate::studio::Message;
use crate::studio::authoring;
use crate::studio::run::project::Game;
use crate::studio::trust::{self, Warrant};
use builder::{
    CommitGate, Finding, Generation, Level, Migration, Profile, Purpose, Store, StoreError,
};
use compiler::Generated;
use iced::Task;
use iced::futures::channel::oneshot;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use visual::catalog::Catalog;

/// Why a worker gave no answer.
const LOST: &str = "The work ended without an answer";

/// Run `job` on a thread of its own and deliver what it answers. A thread
/// that could not start, or ended without answering, is an error of that
/// work, not a cancellation.
pub(in crate::studio) fn spawn<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
    message: impl FnOnce(Result<T, &'static str>) -> Message + Send + 'static,
) -> Task<Message> {
    let (send, receive) = oneshot::channel();
    let spawned = std::thread::Builder::new().spawn(move || {
        drop(send.send(job()));
    });
    match spawned {
        Ok(_thread) => Task::perform(receive, move |answer| message(answer.map_err(|_| LOST))),
        Err(_unspawned) => Task::done(message(Err(LOST))),
    }
}

const CHANGED: &str =
    "A document of the project was changed by another program while it was building. Build again.";

/// What a build needs besides the document.
pub(super) struct Native {
    pub(super) root: PathBuf,
    pub(super) profile: Profile,
    pub(super) engine: PathBuf,
}

/// Compiling, and building when asked: everything before the decision to
/// activate.
pub(in crate::studio) struct Work {
    pub(super) token: u64,
    pub(super) asked: Asked,
    pub(super) native: Option<Native>,
    /// What a native build of a project asks before it runs anything.
    pub(super) warrant: Option<Warrant>,
    /// The project of the window, when its library is meant for it.
    pub(super) destined: Option<Destined>,
    pub(super) cancel: Arc<AtomicBool>,
}

/// A library Cargo built and the engine loaded, not yet the active one.
#[derive(Clone, Debug)]
pub(crate) struct Candidate {
    pub(crate) generation: Generation,
    pub(super) crate_dir: PathBuf,
}

/// How long the parts of the work took; what did not happen is absent.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Durations {
    pub(super) compile: Option<Duration>,
    pub(super) build: Option<builder::Spent>,
}

#[derive(Clone, Debug, Default)]
pub struct Finished {
    pub(super) spent: Durations,
    /// The source that was emitted, when the compiler accepted the document.
    pub(crate) generated: Option<Arc<Generated>>,
    pub(crate) candidate: Option<Candidate>,
    pub(super) tools: Kit,
    pub(crate) lines: Vec<Line>,
    /// The documents of the project that were read from their files.
    pub(super) closed: Vec<Closed>,
    pub(super) documents: Documents,
    /// The project of the preferences is made of other documents, so this
    /// library is not for it.
    pub(super) elsewhere: bool,
    /// The compiler refused the document.
    pub(super) refused: bool,
    pub(super) canceled: bool,
    /// What the machine lacks, when that is why nothing was built.
    pub(super) lacks: Vec<Finding>,
}

impl Finished {
    pub(super) fn failed(text: String, target: Option<Target>) -> Self {
        Self {
            lines: vec![Line {
                level: Level::Error,
                text,
                target,
            }],
            ..Self::default()
        }
    }
}

/// What the machine lacks, each lack in the author's words and then in the
/// tool's. No node is blamed for it.
fn lacking(findings: &[Finding]) -> Vec<Line> {
    let line = |level, text: &str| Line {
        level,
        text: text.to_owned(),
        target: None,
    };
    findings
        .iter()
        .flat_map(|finding| {
            [
                line(Level::Error, authoring::message(finding)),
                line(Level::Note, &finding.detail),
            ]
        })
        .collect()
}

fn lines_of(generated: &Generated, error: &StoreError) -> Vec<Line> {
    match error {
        StoreError::Failed { report, stderr } => {
            diagnostics::failure(generated, &report.diagnostics, stderr)
        }
        StoreError::Environment(findings) => lacking(findings),
        other => vec![Line {
            level: Level::Error,
            text: other.to_string(),
            target: None,
        }],
    }
}

/// A build that failed with nothing that leads to a node: the machine is asked
/// once whether it is why. Nothing is built again.
pub(super) fn unlocated(
    generated: &Generated,
    error: &StoreError,
    native: (&Path, &Path),
    cancel: &AtomicBool,
    done: &mut Finished,
) {
    let lines = lines_of(generated, error);
    match error {
        StoreError::Environment(findings) => done.lacks.clone_from(findings),
        StoreError::Failed { .. } if lines.iter().all(|line| line.target.is_none()) => {
            let (engine, root) = native;
            let report =
                builder::check(Purpose::Build, Some(engine), root, Some(generated), cancel);
            match report {
                Ok(report) if !report.ready() => {
                    done.lines.extend(lacking(&report.findings));
                    done.lacks = report.findings;
                }
                Err(builder::Failure::Cancelled) => {
                    done.canceled = true;
                    return;
                }
                _ => done.lines.push(Line {
                    level: Level::Error,
                    text: String::from(
                        "The native build failed. Your last working library is unchanged.",
                    ),
                    target: None,
                }),
            }
        }
        _ => {}
    }
    done.lines.extend(lines);
}

impl Work {
    pub(in crate::studio) fn token(&self) -> u64 {
        self.token
    }

    pub(in crate::studio) fn run(self) -> Finished {
        let (mut done, parts) = self.finished();
        let generated = done.generated.as_deref();
        let warnings = generated.map_or(&[][..], |held| held.warnings.as_slice());
        placed_after(&parts, warnings, &mut done.lines);
        done.documents = parts.into();
        done
    }

    /// What the engine itself states, for a build asked for before anything was kept of it:
    /// what is only of the editor is refused all the same. Asked once, later builds read it.
    fn engine_alone(&self) -> Result<Option<Catalog>, String> {
        match (&self.asked.reference, &self.native) {
            (None, Some(native)) => {
                let engine = Some(native.engine.as_path());
                let kept = builder::stored(&native.root, engine, &self.cancel);
                if let Some(kept) = kept.filter(|kept| kept.current) {
                    return Ok(Some(kept.catalog));
                }
                builder::refresh(&native.root, engine, &self.cancel)
                    .map(Some)
                    .map_err(|error| error.to_string())
            }
            _ => Ok(None),
        }
    }

    /// What the request came to, and the documents its lines lead into.
    fn finished(self) -> (Finished, Vec<Part>) {
        if let Err(why) = trust::check(self.warrant.as_ref()) {
            return (Finished::failed(why, None), Vec::new());
        }
        let started = Instant::now();
        // What the documents themselves get wrong is told first. A program they make
        // is not built unless what is only of the editor could be checked.
        let engine = self.engine_alone();
        let known = engine.as_ref().ok().and_then(Option::as_ref);
        let outcome = self
            .asked
            .compiled((known, self.native.as_ref()), &self.cancel)
            .and_then(|held| match engine {
                Ok(_) => Ok(held),
                Err(why) => Err(Box::new(Finished::failed(why, None))),
            });
        let spent = Durations {
            compile: Some(started.elapsed()),
            build: None,
        };
        let (generated, tools, closed, notes, parts) = match outcome {
            Ok(held) => (
                held.generated,
                held.tools,
                held.closed,
                held.notes,
                held.parts,
            ),
            Err(mut refused) => {
                refused.spent = spent;
                refused.canceled = self.cancel.load(Ordering::Acquire);
                // What was refused already says where.
                return (*refused, Vec::new());
            }
        };
        // What is only looked at is what the document in front makes.
        let shown = tools.clone().flatten();
        let shown = shown.filter(|_| self.native.is_none() && self.asked.is_tool());
        let generated = Arc::new(if let Some(tools) = shown {
            tools
        } else {
            generated
        });
        let mut done = Finished {
            spent,
            lines: { generated.warnings.iter().map(warned) }
                .chain(notes)
                .collect(),
            generated: Some(Arc::clone(&generated)),
            closed,
            ..Finished::default()
        };
        let Some(native) = self.native else {
            return (done, parts);
        };
        if generated.tools {
            return (Finished::failed(ALONE.to_owned(), None), parts);
        }
        match self.asked.is_elsewhere(&self.cancel) {
            Ok(elsewhere) => done.elsewhere = elsewhere,
            Err(why) => return (Finished::failed(why, None), parts),
        }
        // A document that runs alone never reaches the project.
        let own = self.destined.as_ref().filter(|_| !done.elsewhere);
        if let Some(Err(why)) = own.map(Destined::admit) {
            return (Finished::failed(why, None), parts);
        }
        let asked = (native.engine.as_path(), native.root.as_path());
        let built = Store::open(&native.root)
            .map(|store| self.asked.home(store, &native, done.elsewhere))
            .and_then(|store| {
                for entry in store.retained() {
                    done.lines.push(Line {
                        level: Level::Warning,
                        text: [
                            "Unrecognized store entry preserved: ",
                            &entry.to_string_lossy(),
                        ]
                        .concat(),
                        target: None,
                    });
                }
                let built = store.build(&generated, native.profile, &self.cancel)?;
                Ok((built, store.crate_dir(native.profile), store))
            });
        match built {
            Ok((built, crate_dir, store)) => {
                done.spent.build = Some(built.spent);
                let warnings = built.report.diagnostics.iter();
                let warnings = warnings.filter(|item| item.level == Level::Warning);
                done.lines.extend(diagnostics::lines(&generated, warnings));
                let candidate = Candidate {
                    generation: built.generation,
                    crate_dir,
                };
                done.tools = match tools.filter(|_| !done.elsewhere) {
                    None => Kit::Unknown,
                    Some(None) => Kit::None,
                    Some(Some(tools)) => {
                        // Another Cargo run: not started once the grant is gone.
                        if let Err(why) = trust::check(self.warrant.as_ref()) {
                            return (Finished::failed(why, None), parts);
                        }
                        let tools = Arc::new(tools);
                        match store.build(&tools, native.profile, &self.cancel) {
                            Ok(built) => Kit::Built(Box::new(built.generation), tools),
                            Err(error) => {
                                return (
                                    unbuilt(done, (&tools, &error), asked, &self.cancel),
                                    parts,
                                );
                            }
                        }
                    }
                };
                self.asked.translated(&parts, &mut done);
                done.candidate = Some(candidate);
            }
            Err(error) => {
                return (
                    unbuilt(done, (&generated, &error), asked, &self.cancel),
                    parts,
                );
            }
        }
        (done, parts)
    }
}

/// A request whose library could not be built.
fn unbuilt(
    mut done: Finished,
    (generated, error): (&Generated, &StoreError),
    native: (&Path, &Path),
    cancel: &AtomicBool,
) -> Finished {
    if matches!(error, StoreError::Cargo(builder::Failure::Cancelled)) {
        done.canceled = true;
    } else {
        unlocated(generated, error, native, cancel, &mut done);
    }
    done
}

/// Activating a candidate, raced against Cancel by the gate.
pub(in crate::studio) struct Committal {
    pub(super) token: u64,
    pub(super) root: PathBuf,
    pub(super) engine: PathBuf,
    pub(super) generation: Generation,
    pub(super) source: Source,
    /// Where the open documents it was made from are.
    pub(super) open: Vec<PathBuf>,
    pub(super) warrant: Option<Warrant>,
    pub(super) cancel: Arc<AtomicBool>,
    pub(super) gate: Arc<CommitGate>,
}

impl Committal {
    pub(in crate::studio) fn run(&self) -> Result<(), String> {
        trust::check(self.warrant.as_ref())?;
        if let Some(folder) = self.source.folder() {
            let closed = self.source.closed();
            if !folder.unchanged(&self.open, closed, &self.cancel)? {
                return Err(String::from(CHANGED));
            }
        }
        Store::open(&self.root)
            .map(|store| store.with_engine(self.engine.clone()))
            .and_then(|store| store.activate_checked(&self.generation, &self.cancel, &self.gate))
            .map_err(|error| error.to_string())
    }

    pub(super) fn spawn(self) -> Task<Message> {
        let token = self.token;
        spawn(
            move || self.run(),
            move |answer| {
                let answer = answer.map_err(str::to_owned).and_then(|done| done);
                Message::Build(Msg::Committed(token, answer))
            },
        )
    }
}

/// Putting an activated library into the project that runs it.
pub(in crate::studio) struct Installation {
    pub(super) token: u64,
    pub(super) game: Game,
    pub(super) generation: Generation,
    pub(super) generated: Arc<Generated>,
    /// Where the editor keeps its own records.
    pub(super) state: PathBuf,
    /// What its author allowed to be changed in the scenes.
    pub(super) allowed: Option<Arc<Migration>>,
    /// What a preview takes from the project.
    pub(super) assets: Assets,
    pub(super) warrant: Option<Warrant>,
}

impl Installation {
    pub(in crate::studio) fn run(&self) -> Result<Outcome, String> {
        // Nothing is installed in a project whose files are not settled.
        crate::storage::resource_tools::settled(&self.state, self.game.dir())?;
        trust::check(self.warrant.as_ref())?;
        let publication = Publication {
            game: &self.game,
            generation: &self.generation,
            contract: &self.generated.contract,
            state: &self.state,
            allowed: self.allowed.as_deref(),
            assets: &self.assets,
            cancel: &AtomicBool::new(false),
        };
        publication.run()
    }

    pub(super) fn spawn(self) -> Task<Message> {
        let token = self.token;
        spawn(
            move || self.run(),
            move |answer| {
                let answer = answer.map_err(str::to_owned).and_then(|done| done);
                Message::Build(Msg::Installed(token, answer))
            },
        )
    }
}
