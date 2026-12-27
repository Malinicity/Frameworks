//! The thread that owns the debugging session. The system ties a debugged
//! process to the thread that started it, so everything that touches the
//! session happens here, and the interface talks to it through a channel.
//! Pausing and ending are flags, because the thread is busy while the game
//! runs.

use super::judge::{Rules, judge};
use super::report::Marks;
use super::sites::{Group, Sites};
use super::traced::Feed;
use super::values::Call;
use crate::studio::build::Library;
use crate::studio::trust::{self, Warrant};
use debugger::Passage;
use debugger::{Launch, Session, Stop};
use iced::futures::channel::mpsc as stream;
use iced::futures::channel::oneshot;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, mpsc};
use std::time::Duration;

/// A run has no time limit of its own: only a stop, an exit or a pause ends it.
const UNBOUNDED: Duration = Duration::from_secs(60 * 60 * 24 * 365);

#[derive(Clone, Copy, Debug)]
pub(super) enum Command {
    Resume,
    /// To the next line of the function that is stopped.
    Over,
    /// Into the call the stop is at, when it calls generated code.
    Into,
    /// Until the function that is stopped returns.
    Out,
}

#[derive(Clone, Debug)]
pub enum Event {
    Stopped {
        stop: Stop,
        /// The instance the stopped code runs for, when the frame holds it.
        instance: Option<u64>,
        /// The calls it is inside of, innermost first, with what each holds.
        levels: Vec<Call>,
        /// The instances the game says ran.
        lived: Vec<debugger::Lived>,
        /// Instances that reached a breakpoint during this run and were passed
        /// over because another one was selected.
        passed: Vec<u64>,
        unresolved: Vec<debugger::Breakpoint>,
    },
    Failed(String),
}

struct Request {
    command: Command,
    reply: oneshot::Sender<Event>,
}

pub(super) struct Handle {
    requests: mpsc::Sender<Request>,
    pause: Arc<AtomicBool>,
    ending: Arc<AtomicBool>,
    /// The one instance whose breakpoints stop the game; 0 is all of them.
    only: Arc<AtomicU64>,
    /// What keeps its breakpoints those of the documents, in a debug run.
    pub(super) marks: Option<Marks>,
    /// Why its game could not be ended cleanly, should that happen.
    pub(super) closed: Option<oneshot::Receiver<String>>,
}

impl Handle {
    /// Launch the engine under the debugger. Nothing of the game runs until
    /// the first `Resume`.
    pub(super) fn start(
        mut launch: Launch,
        points: Vec<Group>,
        sites: Arc<Sites>,
        installed: Option<Arc<Library>>,
        before: Before,
        records: Option<Records>,
    ) -> io::Result<Self> {
        let pause = Arc::new(AtomicBool::new(false));
        launch.pause = Arc::clone(&pause);
        let ending = Arc::new(AtomicBool::new(false));
        let (send, receive) = mpsc::channel();
        let flag = Arc::clone(&ending);
        let only = Arc::new(AtomicU64::new(0));
        let filter = Arc::clone(&only);
        let (unclosed, closed) = oneshot::channel();
        std::thread::Builder::new()
            .name(String::from("debug session"))
            .spawn(move || {
                work(Work {
                    launch,
                    installed,
                    before,
                    records,
                    points,
                    sites,
                    requests: receive,
                    ending: flag,
                    only: filter,
                    unclosed,
                });
            })?;
        Ok(Self {
            requests: send,
            pause,
            ending,
            only,
            marks: None,
            closed: Some(closed),
        })
    }

    /// Ask for the next stop. `false` when the session is gone.
    pub(super) fn ask(&self, command: Command, reply: oneshot::Sender<Event>) -> bool {
        self.requests.send(Request { command, reply }).is_ok()
    }

    /// Stop only for breakpoints reached by `instance`; none is all of them.
    pub(super) fn select(&self, instance: Option<u64>) {
        self.only
            .store(instance.map_or(0, |held| held.max(1)), Ordering::Release);
    }

    pub(super) fn pause(&self) {
        self.pause.store(true, Ordering::Release);
    }

    /// End the game and the session.
    pub(super) fn end(self) {
        drop(self);
    }
}

/// A session nobody can ask any more ends its game, running or held.
impl Drop for Handle {
    fn drop(&mut self) {
        self.ending.store(true, Ordering::Release);
        self.pause.store(true, Ordering::Release);
    }
}

/// Held while the engine imports the files of a project: the games of one run
/// start together, and only one in this process may write there at a time.
static IMPORTING: Mutex<()> = Mutex::new(());

/// The turn to have the engine import.
pub(in crate::studio) fn importing() -> MutexGuard<'static, ()> {
    // One that a thread died holding guards no data.
    match IMPORTING.lock() {
        Ok(held) => held,
        Err(left) => left.into_inner(),
    }
}

/// What is asked and done before the game starts.
#[derive(Default)]
pub(super) struct Before {
    /// The project whose files Godot has to import first.
    pub(super) import: Option<PathBuf>,
    /// Whether other games of the run are started on that project, one of
    /// which may have imported it by the time this one can.
    pub(super) shared: bool,
    /// Asked again before the import and before the game, when they are of a
    /// project.
    pub(super) warrant: Option<Warrant>,
}

/// What a Debug build records and takes while it runs. A Release build has
/// none of it.
pub(super) struct Records {
    /// Where what the game passes through is told.
    pub(super) heard: stream::Sender<Passage>,
    /// Where later breakpoints come from.
    pub(super) changes: mpsc::Receiver<Vec<Group>>,
    /// Where its waits and costs are left, and who is told of them.
    pub(super) feed: Arc<Feed>,
    pub(super) notice: stream::Sender<()>,
    /// What its breakpoints do when they are reached.
    pub(super) rules: Arc<Mutex<Rules>>,
}

/// Follow what `records` takes of the game of `session`.
fn follow(
    session: &mut Session,
    sites: &Arc<Sites>,
    records: Records,
) -> Result<(), debugger::Error> {
    let Records {
        mut heard,
        changes,
        feed,
        notice,
        rules,
    } = records;
    session.take_points_from(changes);
    session.judge_with(judge(rules, Arc::clone(sites), notice.clone()));
    let sink = move |passage: &mut Passage| {
        // The interface is busy: what arrived waits for it.
        if let Err(full) = heard.try_send(std::mem::take(passage)) {
            *passage = full.into_inner();
        }
    };
    session.follow(compiler::PASSED_SYMBOL, Box::new(sink));
    session.follow_values(compiler::VALUES_SYMBOL, compiler::PASSED_SYMBOL);
    session.link_waits(compiler::WAITS_SYMBOL, sites.links());
    let (into, mut told) = (Arc::clone(&feed), notice.clone());
    session.follow_waits(
        compiler::WAITS_SYMBOL,
        Box::new(move |found| {
            if into.waited(found) {
                // A full channel has a notice on its way already.
                drop(told.try_send(()));
            }
        }),
    );
    let (into, mut told) = (Arc::clone(&feed), notice.clone());
    session.follow_inspection(
        compiler::INSPECTED_SYMBOL,
        Arc::clone(&feed.asked),
        Box::new(move |found| {
            into.inspected(found);
            drop(told.try_send(()));
        }),
    );
    let mut told = notice;
    session.follow_profile(
        compiler::PROFILE_SYMBOL,
        Box::new(move |profile| {
            feed.costed(profile);
            drop(told.try_send(()));
        }),
    );
    session.last_look_at(compiler::CLOSING_SYMBOL)
}

/// What the thread of a session is given when it starts.
struct Work {
    records: Option<Records>,
    installed: Option<Arc<Library>>,
    before: Before,
    launch: Launch,
    points: Vec<Group>,
    /// The generated lines of the game that is running.
    sites: Arc<Sites>,
    requests: mpsc::Receiver<Request>,
    ending: Arc<AtomicBool>,
    only: Arc<AtomicU64>,
    unclosed: oneshot::Sender<String>,
}

/// The generated file and line a stop is at.
pub(super) fn place_of(stop: &Stop) -> Option<(&str, u32)> {
    let frame = match stop {
        Stop::Breakpoint { frame, .. } | Stop::Stepped { frame } | Stop::Paused { frame } => frame,
        Stop::Exited(_) => return None,
    };
    frame.file.as_deref().zip(frame.line)
}

/// The instance the code at the stop runs for, judged by where the stop is
/// and not by any breakpoint that was reached before.
fn instance_of(session: &Session, sites: &Sites, stop: &Stop) -> Option<u64> {
    let (file, line) = place_of(stop)?;
    session.instance(sites.role(file, line))
}

/// The calls, each followed by the uses of macros and collapsed graphs its node
/// was expanded through, the innermost first. They are no calls of the machine:
/// each holds what the frame it is part of holds.
pub(super) fn with_uses(session: &mut Session, sites: &Sites, calls: Vec<Call>) -> Vec<Call> {
    let Ok(frames) = session.stack() else {
        return calls;
    };
    // The frames `calls` were made of, in the same order.
    let places = frames.iter().filter_map(|frame| {
        let at = frame.file.as_deref().zip(frame.line)?;
        (!sites.targets(at.0, at.1).is_empty()).then_some(at)
    });
    let mut found = Vec::with_capacity(calls.len());
    for (call, (file, line)) in calls.into_iter().zip(places) {
        let uses = sites.uses_around(file, line);
        let held = uses.into_iter().rev().map(|used| Call {
            function: call.function.clone(),
            targets: vec![used],
            readings: call.readings.clone(),
            continuation: None,
        });
        let held: Vec<Call> = held.collect();
        found.push(call);
        found.extend(held);
    }
    found
}

fn work(mut job: Work) {
    let records = job.records.take();
    // Each game is checked against the library that was built, for itself.
    let exact = || match (&job.installed, &job.launch.library) {
        (Some(ready), Some(path)) if ready.installed.library() == path => ready.installed.check(),
        (None, None) => Ok(()),
        _ => Err(io::Error::other("missing project lease")),
    };
    let warrant = job.before.warrant.as_ref();
    let admitted = || trust::check(warrant).map_err(io::Error::other);
    // Stop ends an import as it ends the game that would follow it.
    let ready = exact().and_then(|()| match &job.before.import {
        Some(project) => {
            let _turn = importing();
            admitted()?;
            if job.before.shared && !builder::import_due(project, &job.ending)? {
                Ok(())
            } else {
                builder::import(&job.launch.program, project, &job.ending)
            }
        }
        None => Ok(()),
    });
    // An import, and the wait for one, take long enough for it to change.
    let ready = ready.and_then(|()| exact());
    if job.ending.load(Ordering::Acquire) {
        return;
    }
    if let Err(error) = ready {
        if let Ok(request) = job.requests.recv() {
            drop(request.reply.send(Event::Failed(error.to_string())));
        }
        return;
    }
    // An import takes long enough for a grant to be withdrawn meanwhile.
    let launched = admitted()
        .map_err(debugger::Error::from)
        .and_then(|()| Session::launch(&job.launch));
    let unclosed = job.unclosed;
    let started = launched.and_then(|mut session| {
        // Nobody listening is an editor that closed.
        session.report_to(Box::new(move |error| {
            drop(unclosed.send(error.to_string()));
        }));
        for group in &job.points {
            session.add_group(group.clone())?;
        }
        // A step goes from node to node, however a node was written.
        session.step_by(job.sites.operations());
        if let Some(records) = records {
            follow(&mut session, &job.sites, records)?;
        }
        Ok(session)
    });
    let mut session = match started {
        Ok(session) => session,
        Err(error) => {
            if let Ok(request) = job.requests.recv() {
                drop(request.reply.send(Event::Failed(error.to_string())));
            }
            return;
        }
    };
    while let Ok(request) = job.requests.recv() {
        let mut passed = Vec::new();
        let outcome = match request.command {
            Command::Resume => session
                .run(UNBOUNDED)
                .and_then(|stop| session.only_instance(stop, UNBOUNDED, &job.only, &mut passed)),
            Command::Over => session.step_selected(
                debugger::Step::Over,
                job.sites.files(),
                &job.only,
                &mut passed,
            ),
            Command::Into => session.step_selected(
                debugger::Step::Into,
                job.sites.files(),
                &job.only,
                &mut passed,
            ),
            Command::Out => session.step_selected(
                debugger::Step::Out,
                job.sites.files(),
                &job.only,
                &mut passed,
            ),
        };
        let unresolved = session.take_unresolved();
        let (event, over) = match outcome {
            Ok(Stop::Exited(code)) => (
                Event::Stopped {
                    stop: Stop::Exited(code),
                    instance: None,
                    levels: Vec::new(),
                    lived: Vec::new(),
                    passed,
                    unresolved,
                },
                true,
            ),
            Ok(stop) => {
                job.sites.viewing(place_of(&stop), session.use_depth());
                let instance = instance_of(&session, &job.sites, &stop);
                let shown = session.shown();
                let levels = super::values::levels(&mut session, &job.sites, shown.as_ref());
                let levels = with_uses(&mut session, &job.sites, levels);
                let lived = shown.map(|shown| shown.instances);
                (
                    Event::Stopped {
                        stop,
                        instance,
                        levels,
                        lived: lived.into_iter().flatten().collect(),
                        passed,
                        unresolved,
                    },
                    false,
                )
            }
            Err(error) => (Event::Failed(error.to_string()), true),
        };
        drop(request.reply.send(event));
        if over || job.ending.load(Ordering::Acquire) {
            break;
        }
    }
}
