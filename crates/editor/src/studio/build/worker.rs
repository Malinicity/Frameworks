//! The work of a request, done away from the interface. Every piece owns what
//! it needs and answers with a value; none of them touches the studio.

use super::{Line, Msg, Target, diagnostics, target::target_of};
use crate::studio::Message;
use crate::studio::run::project::{self, Game};
use builder::{CommitGate, Generation, Level, Profile, Store, StoreError};
use compiler::{Generated, Input, compile};
use iced::Task;
use iced::futures::channel::oneshot;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use visual::authoring::Authoring;
use visual::document::DocumentData;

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
    pub(super) root: u64,
    pub(super) documents: Vec<(u64, DocumentData)>,
    pub(super) native: Option<Native>,
    pub(super) cancel: Arc<AtomicBool>,
}

/// A library Cargo built and the engine loaded, not yet the active one.
#[derive(Clone, Debug)]
pub(super) struct Candidate {
    pub(super) generation: Generation,
    pub(super) crate_dir: PathBuf,
}

#[derive(Clone, Debug, Default)]
pub struct Finished {
    /// The source that was emitted, when the compiler accepted the document.
    pub(super) generated: Option<Arc<Generated>>,
    pub(super) candidate: Option<Candidate>,
    pub(super) lines: Vec<Line>,
    /// The compiler refused the document.
    pub(super) refused: bool,
    pub(super) canceled: bool,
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

fn compiled(root: u64, documents: &[(u64, DocumentData)]) -> Result<Generated, Box<Finished>> {
    let mut held = Vec::with_capacity(documents.len());
    for (key, data) in documents {
        let restored = Authoring::restore(data)
            .map_err(|error| Box::new(Finished::failed(error.message().to_owned(), None)))?;
        held.push((*key, restored));
    }
    let Some((_, main)) = held.iter().find(|(key, _)| *key == root) else {
        let text = String::from("The document is not open");
        return Err(Box::new(Finished::failed(text, None)));
    };
    Input::capture(main, |id| {
        let found = held.iter().find(|(_, other)| other.id() == id);
        found.map(|(_, other)| other)
    })
    .and_then(|input| compile(&input))
    .map_err(|refusal| {
        let target = refusal.origin.as_ref().and_then(target_of);
        Box::new(Finished {
            refused: true,
            ..Finished::failed(refusal.to_string(), target)
        })
    })
}

fn lines_of(generated: &Generated, error: &StoreError) -> Vec<Line> {
    match error {
        StoreError::Failed { report, stderr } => {
            diagnostics::failure(generated, &report.diagnostics, stderr)
        }
        other => vec![Line {
            level: Level::Error,
            text: other.to_string(),
            target: None,
        }],
    }
}

impl Work {
    pub(in crate::studio) fn token(&self) -> u64 {
        self.token
    }

    pub(in crate::studio) fn run(self) -> Finished {
        let generated = match compiled(self.root, &self.documents) {
            Ok(generated) => Arc::new(generated),
            Err(refused) => return *refused,
        };
        let mut done = Finished {
            lines: generated
                .warnings
                .iter()
                .map(|warning| Line {
                    level: Level::Warning,
                    text: [warning.id, ": ", warning.message].concat(),
                    target: target_of(&warning.origin),
                })
                .collect(),
            generated: Some(Arc::clone(&generated)),
            ..Finished::default()
        };
        let Some(native) = self.native else {
            return done;
        };
        let built = Store::open(&native.root)
            .map(|store| store.with_engine(native.engine))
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
                Ok((built, store.crate_dir(&generated, native.profile)))
            });
        match built {
            Ok((built, crate_dir)) => {
                let warnings = built.report.diagnostics.iter();
                let warnings = warnings.filter(|item| item.level == Level::Warning);
                done.lines.extend(diagnostics::lines(&generated, warnings));
                done.candidate = Some(Candidate {
                    generation: built.generation,
                    crate_dir,
                });
            }
            Err(StoreError::Cargo(builder::Failure::Cancelled)) => done.canceled = true,
            Err(error) => done.lines.extend(lines_of(&generated, &error)),
        }
        done
    }
}

/// Activating a candidate, raced against Cancel by the gate.
pub(in crate::studio) struct Committal {
    pub(super) token: u64,
    pub(super) root: PathBuf,
    pub(super) engine: PathBuf,
    pub(super) generation: Generation,
    pub(super) cancel: Arc<AtomicBool>,
    pub(super) gate: Arc<CommitGate>,
}

impl Committal {
    pub(super) fn run(&self) -> Result<(), String> {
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
}

impl Installation {
    pub(super) fn run(&self) -> Result<Arc<builder::Installed>, String> {
        project::prepare(&self.game, &self.generation)
            .map(Arc::new)
            .map_err(|error| error.to_string())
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
