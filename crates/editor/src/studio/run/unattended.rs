//! The game of a project run with nobody at the window, for the machine
//! interface: what Run builds, guards and starts, bounded in time. The process
//! started here is the only one ended here.

use super::clock::Clock;
use super::pictures;
use super::printout::{self, Printout};
use super::project;
use super::sites::Sites;
use super::values::{Call, levels};
use super::worker::{place_of, with_uses};
use crate::storage;
use crate::studio::build::{Made, Making, Target};
use crate::studio::trust::{self, SAFE_MODE};
use builder::Profile;
use debugger::{Launch, Session, Step, Stop};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use visual::document::GraphId;

#[cfg(test)]
std::thread_local! {
    /// How long a test holds the game at each stop, beyond what reading it takes.
    pub(super) static LINGER: std::cell::Cell<Duration> =
        const { std::cell::Cell::new(Duration::ZERO) };
}

/// Why nothing ran, or did not run to an end.
pub(crate) enum Failed {
    /// Building or installing did not end.
    Build(String),
    /// The library is in the project, and the game could not be started on it.
    Start(String),
}

/// A node to stop at.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Point {
    pub(crate) document: u128,
    pub(crate) graph: GraphId,
    pub(crate) node: usize,
}

/// What is asked of one session.
#[derive(Default)]
pub(crate) struct Plan {
    pub(crate) points: Vec<Point>,
    /// What is done after each stop, in order; `None` goes on to the next
    /// breakpoint. The session ends at the stop after the last one.
    pub(crate) steps: Vec<Option<Step>>,
    /// Whether the values each call holds are read.
    pub(crate) values: bool,
    /// How many of the last lines the game prints are answered; the usual
    /// number when it is not said.
    pub(crate) lines: Option<usize>,
    /// The scene the game starts instead of its main one.
    pub(crate) scene: Option<String>,
    /// The argument of the actions the game is driven with.
    pub(crate) input: Option<String>,
    /// Where the game writes the pictures `input` asks for. The engine then
    /// draws, into a window that is on no screen.
    pub(crate) pictures: Option<PathBuf>,
    /// Where the game keeps `user://` instead of the player's own folder.
    pub(crate) user_data: Option<PathBuf>,
    /// Whether every watched line is kept: what is judged and not answered
    /// has no room to fit in.
    pub(crate) all_watched: bool,
}

/// A user data folder for one run alone: empty when it is made and removed when
/// it is dropped.
pub(crate) struct UserData(PathBuf);

impl UserData {
    pub(crate) fn new() -> std::io::Result<Self> {
        let named = ["frameworks-user-data-", &storage::nonce().to_string()].concat();
        let dir = std::env::temp_dir().join(named);
        std::fs::create_dir(&dir)?;
        Ok(Self(dir))
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.0
    }
}

impl Drop for UserData {
    fn drop(&mut self) {
        // What cannot be removed stays among the temporary files.
        drop(std::fs::remove_dir_all(&self.0));
    }
}

/// What the engine finds the user data folder by: the first on Windows, the
/// second on Linux.
const DATA_HOMES: [&str; 2] = ["APPDATA", "XDG_DATA_HOME"];

/// One time the game stopped.
pub(crate) struct Moment {
    /// The breakpoint that was reached, by its place in the plan; none after a
    /// step.
    pub(crate) point: Option<usize>,
    /// The nodes the line stands for.
    pub(crate) nodes: Vec<Target>,
    /// The calls inside the code of nodes, innermost first.
    pub(crate) calls: Vec<Call>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Ending {
    /// The game ended by itself, with this code.
    Exited(u32),
    TimeLimit,
    /// Every stop that was asked for was taken.
    Stopped,
    /// No breakpoint of the plan is at a node that has code.
    NotStarted,
}

pub(crate) struct Played {
    pub(crate) ending: Ending,
    pub(crate) moments: Vec<Moment>,
    /// Breakpoints of the plan whose node has no line to stop at.
    pub(crate) unmapped: Vec<usize>,
    /// What the game printed.
    pub(crate) log: Printout,
}

/// A project that was built, installed and may be started.
pub(crate) struct Ready {
    launch: Launch,
    sites: Sites,
    /// Whether a run that asks for no picture draws nothing.
    headless: bool,
    /// Whether the game says when it shows its first frame: a Debug build does.
    framed: bool,
    /// Holds the installed library for as long as the game may run.
    _made: Made,
}

/// Build the project of `making` as Run does and put its library in it, under
/// the same guards. Nothing of the game is started. With `headless` it will run
/// without a window, a picture or sound.
pub(crate) fn ready(
    making: &Making,
    headless: bool,
    cancel: &Arc<AtomicBool>,
) -> Result<Ready, Failed> {
    let named = Some(making.project.as_os_str().to_owned());
    let game = project::game_of(named, PathBuf::new()).map_err(Failed::Start)?;
    if let Some(why) = game.lacks() {
        return Err(Failed::Start(String::from(why)));
    }
    let dir = game.dir().to_path_buf();
    admitted(making, &dir)?;
    let made = making.run(cancel).map_err(Failed::Build)?;
    let parts = made.code.as_ref().zip(made.installed());
    let Some(((generated, crate_dir), library)) = parts else {
        let why = String::from("The project has no documents to run");
        return Err(Failed::Build(why));
    };
    // A grant can be withdrawn, and the project changed, while it was built.
    admitted(making, &dir)?;
    let failed = |error: std::io::Error| Failed::Start(error.to_string());
    if builder::import_due(&dir, cancel).map_err(failed)? {
        builder::import(&making.engine, &dir, cancel).map_err(failed)?;
        trust::check(making.warrant.as_ref()).map_err(Failed::Start)?;
    }
    library.installed.check().map_err(failed)?;
    let library = library.installed.library();
    // The symbols stay with the generation that was built, not in the project.
    let built = made.generation.as_ref().map(builder::Generation::library);
    let symbols = built.and_then(Path::parent).map(Path::to_path_buf);
    let symbols =
        symbols.ok_or_else(|| Failed::Start(String::from("The library has no folder")))?;
    let log = ["engine-api-", &storage::nonce().to_string(), ".log"].concat();
    let arguments = vec!["--path".into(), dir.as_os_str().to_owned()];
    Ok(Ready {
        // No window is opened by a test.
        headless: headless || cfg!(test),
        launch: Launch {
            program: making.engine.clone(),
            arguments,
            log: making.state.join(log),
            library: Some(library.to_path_buf()),
            symbols: vec![symbols],
            pause: Arc::new(AtomicBool::new(false)),
        },
        sites: Sites::new(generated, crate_dir),
        framed: making.profile == Profile::Debug,
        _made: made,
    })
}

/// The guards of a start: the grant of this folder, saves that are settled and
/// a project that holds no script or plugin Frameworks does not run.
fn admitted(making: &Making, dir: &Path) -> Result<(), Failed> {
    let warrant = making.warrant.as_ref();
    trust::check(warrant).map_err(Failed::Start)?;
    if warrant.is_some_and(|held| !held.is_for(dir)) {
        return Err(Failed::Start(String::from(SAFE_MODE)));
    }
    storage::resource_tools::settled(&making.state, dir).map_err(Failed::Start)?;
    builder::admit(dir, &AtomicBool::new(false)).map_err(Failed::Start)
}

impl Ready {
    /// Start the game under a session of its own, do what `plan` says within
    /// `limit`, and end it.
    pub(crate) fn play(
        mut self,
        plan: &Plan,
        limit: Duration,
        cancel: &AtomicBool,
    ) -> Result<Played, Failed> {
        let marked = |target: Target| plan.points.iter().any(|point| point.is(target));
        let groups = self.sites.groups(marked);
        let unmapped: Vec<usize> = (plan.points.iter().enumerate())
            .filter(|(_, point)| !groups.iter().any(|(target, _)| point.is(*target)))
            .map(|(at, _)| at)
            .collect();
        if !plan.points.is_empty() && unmapped.len() == plan.points.len() {
            return Ok(Played {
                ending: Ending::NotStarted,
                moments: Vec::new(),
                unmapped,
                log: Printout::default(),
            });
        }
        let arguments = &mut self.launch.arguments;
        match plan.pictures {
            Some(_) => arguments.extend(pictures::engine()),
            None if self.headless => arguments.push("--headless".into()),
            None => {}
        }
        arguments.extend(plan.scene.iter().map(Into::into));
        if self.framed {
            arguments.extend(["--".into(), compiler::CLOCK_ARGUMENT.into()]);
            arguments.extend(plan.input.iter().map(Into::into));
            arguments.extend(plan.pictures.as_deref().map(pictures::argument));
        }
        let clock = Clock::new(limit, self.framed);
        let done = AtomicBool::new(false);
        let pause = Arc::clone(&self.launch.pause);
        let printed = self.launch.log.clone();
        let driven = thread::scope(|scope| {
            // The session is busy while the game runs: this interrupts it.
            scope.spawn(|| {
                while !done.load(Ordering::Acquire) {
                    if cancel.load(Ordering::Acquire) || clock.over(&printed) {
                        pause.store(true, Ordering::Release);
                    }
                    thread::sleep(Duration::from_millis(20));
                }
            });
            let driven = self.drive(plan, &groups, &clock);
            done.store(true, Ordering::Release);
            driven
        });
        // The session is gone by now, and its game with it.
        let watches = if plan.all_watched {
            usize::MAX
        } else {
            printout::WATCHES
        };
        let log = printout::read(&self.launch.log, plan.lines, watches);
        // A log that cannot be removed stays in the folder of the editor.
        drop(std::fs::remove_file(&self.launch.log));
        let (ending, moments) = driven.map_err(|error| Failed::Start(error.to_string()))?;
        Ok(Played {
            ending,
            moments,
            unmapped,
            log,
        })
    }

    fn drive(
        &self,
        plan: &Plan,
        groups: &[(Target, super::sites::Group)],
        clock: &Clock,
    ) -> Result<(Ending, Vec<Moment>), debugger::Error> {
        let data = plan.user_data.as_deref();
        let homes = data.map(|dir| DATA_HOMES.map(|name| (name, dir)));
        let mut session =
            Session::launch_in(&self.launch, homes.as_ref().map_or(&[], |held| held))?;
        // The place in the plan of each breakpoint of the session.
        let mut placed = Vec::new();
        for (target, group) in groups {
            session.add_group(group.clone())?;
            placed.push(plan.points.iter().position(|point| point.is(*target)));
        }
        session.step_by(self.sites.operations());
        if plan.values {
            session.follow_values(compiler::VALUES_SYMBOL, compiler::PASSED_SYMBOL);
        }
        session.link_waits(compiler::WAITS_SYMBOL, self.sites.links());
        let mut steps = plan.steps.iter();
        let mut next = None;
        let mut moments = Vec::new();
        loop {
            let left = clock.latest().saturating_duration_since(Instant::now());
            let stop = match next {
                None => session.run(left)?,
                Some(how) => {
                    let only = AtomicU64::new(0);
                    session.step_selected(how, self.sites.files(), &only, &mut Vec::new())?
                }
            };
            // Reading the stop is no time of the game.
            clock.hold();
            let point = match &stop {
                Stop::Exited(code) => return Ok((Ending::Exited(*code), moments)),
                Stop::Paused { .. } => return Ok((Ending::TimeLimit, moments)),
                Stop::Breakpoint { index, .. } => placed.get(*index).copied().flatten(),
                Stop::Stepped { .. } => None,
            };
            moments.push(self.moment(&mut session, plan, &stop, point));
            #[cfg(test)]
            thread::sleep(LINGER.get());
            match steps.next() {
                Some(step) => next = *step,
                None => return Ok((Ending::Stopped, moments)),
            }
            clock.go_on();
        }
    }

    fn moment(
        &self,
        session: &mut Session,
        plan: &Plan,
        stop: &Stop,
        point: Option<usize>,
    ) -> Moment {
        self.sites.viewing(place_of(stop), session.use_depth());
        let nodes = place_of(stop).map(|(file, line)| self.sites.targets(file, line));
        let shown = plan.values.then(|| session.shown()).flatten();
        let calls = levels(session, &self.sites, shown.as_ref());
        let mut calls = with_uses(session, &self.sites, calls);
        if !plan.values {
            calls.iter_mut().for_each(|call| call.readings.clear());
        }
        Moment {
            point,
            nodes: nodes.into_iter().flatten().collect(),
            calls,
        }
    }
}

impl Point {
    fn is(&self, target: Target) -> bool {
        matches!(target, Target::Node { document, graph, node }
            if document == self.document && graph == self.graph && node.number() == self.node)
    }
}

#[cfg(test)]
mod tests {
    use super::UserData;

    #[test]
    fn a_user_data_folder_is_empty_when_made_and_goes_when_dropped() -> std::io::Result<()> {
        let data = UserData::new()?;
        let dir = data.dir().to_path_buf();
        assert!(std::fs::read_dir(&dir)?.next().is_none());
        std::fs::write(dir.join("save"), "")?;
        drop(data);
        assert!(!dir.exists());
        Ok(())
    }
}
