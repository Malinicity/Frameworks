//! Compiling and building the document in front.
//!
//! Compile is the pure step and runs at once; Build runs Cargo away from the
//! interface and can be canceled. Both report in the Output listing, whose
//! lines lead to the node that produced what they describe, and the generated
//! source is shown as it was emitted. Nothing here runs the result.

use super::{Message, Studio};
use builder::{Generation, Level, Profile, Store, StoreError};
use compiler::{Generated, Input, compile};
use iced::Task;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
mod target;
pub use target::Target;
use target::target_of;

#[derive(Clone, Debug)]
pub enum Msg {
    Compile,
    Build,
    Cancel,
    Profile,
    File(usize),
    /// Show what a line of output, or a stop of the game, points at.
    Goto(Target),
    /// The outcome of the build with this token.
    Done(u64, Box<Finished>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Progress {
    Idle,
    Compiled,
    Refused,
    Building,
    Built(u64),
    Failed,
    Canceled,
    /// Built, but the document changed meanwhile: the result was not kept.
    Superseded,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub(in crate::studio) level: Level,
    pub(in crate::studio) text: String,
    pub(in crate::studio) target: Option<Target>,
}

/// What a successful build left: the library and where its source is.
#[derive(Clone, Debug)]
pub struct Product {
    pub(in crate::studio) generation: Generation,
    pub(in crate::studio) crate_dir: std::path::PathBuf,
    /// The source this library was built from: the lines a debugger reports
    /// are read against it and against no other.
    pub(in crate::studio) generated: Arc<Generated>,
    pub(in crate::studio) profile: Profile,
}

#[derive(Clone, Debug)]
pub struct Finished {
    product: Option<Product>,
    lines: Vec<Line>,
    canceled: bool,
}

pub struct State {
    profile: Profile,
    progress: Progress,
    pub(in crate::studio) generated: Option<Arc<Generated>>,
    /// `Workspace::build_stamp` when the generated source was made: the
    /// document and what it imports, as they were.
    pub(in crate::studio) stamp: u64,
    /// The newest successful build, whatever document it came from.
    pub(in crate::studio) product: Option<Product>,
    pub(in crate::studio) file: usize,
    pub(in crate::studio) lines: Vec<Line>,
    /// What the compiler accepted with a remark; they lead the lines of every build of it.
    warnings: Vec<Line>,
    token: u64,
    cancel: Arc<AtomicBool>,
}

impl State {
    pub(super) fn new() -> Self {
        Self {
            profile: Profile::Debug,
            progress: Progress::Idle,
            generated: None,
            stamp: 0,
            product: None,
            file: 0,
            lines: Vec::new(),
            warnings: Vec::new(),
            token: 0,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(in crate::studio) const fn profile_text(&self) -> &'static str {
        match self.profile {
            Profile::Debug => "Profile: Debug",
            Profile::Release => "Profile: Release",
        }
    }

    pub(in crate::studio) const fn profile_label(&self) -> &'static str {
        match self.profile {
            Profile::Debug => "Debug  ▾",
            Profile::Release => "Release  ▾",
        }
    }

    /// What the build state is, for the toolbar and the source panel.
    pub(in crate::studio) fn label(&self, stamp: u64) -> &'static str {
        let current = self.stamp == stamp;
        match self.progress {
            Progress::Idle => "Not compiled",
            Progress::Refused => "Refused",
            Progress::Building => "Building…",
            Progress::Canceled => "Build canceled",
            Progress::Superseded => "Superseded",
            Progress::Failed => "Build failed",
            Progress::Compiled if current => "Compiled",
            Progress::Built(_) if current => "Built",
            Progress::Compiled | Progress::Built(_) => "Stale",
        }
    }

    pub(in crate::studio) fn building(&self) -> bool {
        self.progress == Progress::Building
    }
}

/// The store of built libraries, beside the recovery folder.
pub(in crate::studio) fn store_root() -> Option<std::path::PathBuf> {
    let recovery = crate::storage::draft::directory()?;
    Some(recovery.parent()?.join("build"))
}

/// Everything Cargo and rustc said, with each message tied to the node whose
/// generated code it points into, when it points into any.
fn lines_of(generated: &Generated, error: &StoreError) -> Vec<Line> {
    match error {
        StoreError::Failed { report, stderr } => {
            let mut lines: Vec<Line> = report
                .diagnostics
                .iter()
                .filter(|item| !matches!(item.level, Level::Note | Level::Help))
                .map(|item| {
                    let at = item.file.as_deref().zip(item.place);
                    let origin =
                        at.and_then(|(file, place)| generated.origin_at(file, place.start));
                    Line {
                        level: item.level,
                        text: item.rendered.trim_end().to_owned(),
                        target: origin.and_then(target_of),
                    }
                })
                .collect();
            if lines.is_empty() {
                lines.push(Line {
                    level: Level::Error,
                    text: stderr.trim_end().to_owned(),
                    target: None,
                });
            }
            lines
        }
        other => vec![Line {
            level: Level::Error,
            text: other.to_string(),
            target: None,
        }],
    }
}

#[cfg(test)]
mod tests;

impl Studio {
    pub(super) fn build_message(&mut self, message: Msg) -> Task<Message> {
        match message {
            Msg::Compile if self.build.building() => {
                self.status = "A build is running · compile again when it is done";
            }
            Msg::Compile => drop(self.compile_front()),
            Msg::Build => return self.build_front(),
            Msg::Cancel => {
                if self.build.building() {
                    self.build.cancel.store(true, Ordering::SeqCst);
                }
            }
            Msg::Profile => {
                self.build.profile = match self.build.profile {
                    Profile::Debug => Profile::Release,
                    Profile::Release => Profile::Debug,
                };
            }
            Msg::File(index) => self.build.file = index,
            Msg::Goto(target) => return self.goto(target),
            Msg::Done(token, finished) => {
                if token == self.build.token && self.build.building() {
                    // Only the request that is still the current one may keep its
                    // result: the document, or something it imports, may have
                    // changed while Cargo worked.
                    let current = self.build.stamp == self.workspace.build_stamp();
                    let built = self.finish_build(*finished, current);
                    if self.run.waiting() {
                        if built {
                            return self.launch_run();
                        }
                        self.run.give_up();
                    }
                }
            }
        }
        Task::none()
    }

    /// Compile the document in front; `None` when it was refused.
    fn compile_front(&mut self) -> Option<Arc<Generated>> {
        self.dock = super::DockTab::Output;
        let document = self.workspace.document()?;
        // The documents it imports are the ones open beside it.
        let open = self.workspace.documents();
        let compiled = Input::capture(document.authoring(), |id| {
            open.iter()
                .find(|other| other.id() == id)
                .map(|other| other.authoring())
        })
        .and_then(|input| compile(&input));
        self.build.stamp = self.workspace.build_stamp();
        self.build.file = 0;
        match compiled {
            Ok(generated) => {
                let made = Arc::new(generated);
                self.build.generated = Some(Arc::clone(&made));
                self.build.progress = Progress::Compiled;
                self.build.warnings = made
                    .warnings
                    .iter()
                    .map(|warning| Line {
                        level: Level::Warning,
                        text: [warning.id, ": ", warning.message].concat(),
                        target: target_of(&warning.origin),
                    })
                    .collect();
                self.build.lines = self.build.warnings.clone();
                self.status = "Compiled · generated source is in Generated Rust";
                Some(made)
            }
            Err(refusal) => {
                self.build.generated = None;
                self.build.progress = Progress::Refused;
                self.build.lines = vec![Line {
                    level: Level::Error,
                    text: refusal.to_string(),
                    target: refusal.origin.as_ref().and_then(target_of),
                }];
                self.status = "The document was refused by the compiler · see Output";
                None
            }
        }
    }

    pub(in crate::studio) fn build_front(&mut self) -> Task<Message> {
        if self.build.building() {
            return Task::none();
        }
        let Some(generated) = self.compile_front() else {
            self.run.give_up();
            return Task::none();
        };
        let Some(root) = store_root() else {
            self.build.progress = Progress::Failed;
            self.run.give_up();
            self.status = "No state folder to build in";
            return Task::none();
        };
        let engine = match super::run::project::engine(self.prefs.engine.as_deref()) {
            Ok(engine) => engine,
            Err(why) => {
                self.build.progress = Progress::Failed;
                self.build.lines.insert(
                    0,
                    Line {
                        level: Level::Error,
                        text: why.to_owned(),
                        target: None,
                    },
                );
                self.run.give_up();
                self.status = why;
                return Task::none();
            }
        };
        self.build.token += 1;
        self.build.cancel = Arc::new(AtomicBool::new(false));
        self.build.progress = Progress::Building;
        self.status = "Building the native library…";
        let (token, profile, cancel) = (
            self.build.token,
            self.build.profile,
            Arc::clone(&self.build.cancel),
        );
        let (send, receive) = iced::futures::channel::oneshot::channel();
        let spawned = std::thread::Builder::new().spawn(move || {
            drop(send.send(run_build(&root, &generated, profile, engine, &cancel)));
        });
        let lost = Finished {
            product: None,
            lines: Vec::new(),
            canceled: true,
        };
        match spawned {
            Ok(_worker) => Task::perform(receive, move |result| {
                let finished = match result {
                    Ok(done) => done,
                    Err(_canceled) => lost.clone(),
                };
                Message::Build(Msg::Done(token, Box::new(finished)))
            }),
            Err(_unspawned) => Task::done(Message::Build(Msg::Done(token, Box::new(lost)))),
        }
    }

    fn activate(&self, product: &Product) -> Result<(), StoreError> {
        let root = store_root().ok_or(StoreError::Refused("there is no state folder"))?;
        Store::open(&root)?.activate(&product.generation)
    }

    /// Record what a build did; whether its library is now the one in use.
    /// The worker only produced a candidate: it becomes the active generation
    /// here, and only when the request is still the current one.
    fn finish_build(&mut self, finished: Finished, current: bool) -> bool {
        self.build.lines = [self.build.warnings.clone(), finished.lines].concat();
        let mut built = false;
        let (progress, status) = match (finished.product, finished.canceled) {
            (Some(_), _) if !current => (
                Progress::Superseded,
                "The document changed while it was building · the result was not kept; build again",
            ),
            (Some(product), _) => match self.activate(&product) {
                Ok(()) => {
                    let number = product.generation.number;
                    self.build.product = Some(product);
                    built = true;
                    (
                        Progress::Built(number),
                        "Built · the library is a new generation",
                    )
                }
                Err(error) => {
                    self.build.lines.push(Line {
                        level: Level::Error,
                        text: error.to_string(),
                        target: None,
                    });
                    (
                        Progress::Failed,
                        "The library could not be activated · see Output",
                    )
                }
            },
            (None, true) => (
                Progress::Canceled,
                "Build canceled · the last good generation is unchanged",
            ),
            (None, false) => (
                Progress::Failed,
                "Build failed · see Output; the last good generation is unchanged",
            ),
        };
        self.build.progress = progress;
        self.status = status;
        built
    }
}

fn run_build(
    root: &std::path::Path,
    generated: &Arc<Generated>,
    profile: Profile,
    engine: std::path::PathBuf,
    cancel: &AtomicBool,
) -> Finished {
    let built = Store::open(root)
        .map(|store| store.with_engine(engine))
        .and_then(|store| {
            let built = store.build(generated, profile, cancel)?;
            let crate_dir = store.crate_dir(generated, profile);
            Ok((built, crate_dir))
        });
    match built {
        Ok((built, crate_dir)) => Finished {
            product: Some(Product {
                generation: built.generation.clone(),
                crate_dir,
                generated: Arc::clone(generated),
                profile,
            }),
            lines: built
                .report
                .diagnostics
                .iter()
                .filter(|item| item.level == Level::Warning)
                .map(|item| Line {
                    level: item.level,
                    text: item.rendered.trim_end().to_owned(),
                    target: None,
                })
                .collect(),
            canceled: false,
        },
        Err(StoreError::Cargo(builder::Failure::Cancelled)) => Finished {
            product: None,
            lines: Vec::new(),
            canceled: true,
        },
        Err(error) => Finished {
            product: None,
            lines: lines_of(generated, &error),
            canceled: false,
        },
    }
}
