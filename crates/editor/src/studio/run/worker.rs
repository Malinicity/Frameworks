//! The thread that owns the debugging session. The system ties a debugged
//! process to the thread that started it, so everything that touches the
//! session happens here, and the interface talks to it through a channel.
//! Pausing and ending are flags, because the thread is busy while the game
//! runs.

use debugger::{Breakpoint, Launch, Local, Session, Stop};
use iced::futures::channel::oneshot;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

/// A run has no time limit of its own: only a stop, an exit or a pause ends it.
const UNBOUNDED: Duration = Duration::from_secs(60 * 60 * 24 * 365);

#[derive(Clone, Copy, Debug)]
pub(super) enum Command {
    Resume,
    Step,
}

#[derive(Clone, Debug)]
pub enum Event {
    Stopped {
        stop: Stop,
        /// The instance the stopped code runs for, when the frame holds it.
        instance: Option<u64>,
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
}

impl Handle {
    /// Launch the engine under the debugger. Nothing of the game runs until
    /// the first `Resume`.
    pub(super) fn start(mut launch: Launch, points: Vec<Breakpoint>) -> io::Result<Self> {
        let pause = Arc::new(AtomicBool::new(false));
        launch.pause = Arc::clone(&pause);
        let ending = Arc::new(AtomicBool::new(false));
        let (send, receive) = mpsc::channel();
        let flag = Arc::clone(&ending);
        std::thread::Builder::new()
            .name(String::from("debug session"))
            .spawn(move || work(&launch, &points, &receive, &flag))?;
        Ok(Self {
            requests: send,
            pause,
            ending,
        })
    }

    /// Ask for the next stop. `false` when the session is gone.
    pub(super) fn ask(&self, command: Command, reply: oneshot::Sender<Event>) -> bool {
        self.requests.send(Request { command, reply }).is_ok()
    }

    pub(super) fn pause(&self) {
        self.pause.store(true, Ordering::Release);
    }

    /// End the game and the session.
    pub(super) fn end(self) {
        self.ending.store(true, Ordering::Release);
        self.pause.store(true, Ordering::Release);
    }
}

fn work(
    launch: &Launch,
    points: &[Breakpoint],
    requests: &mpsc::Receiver<Request>,
    ending: &AtomicBool,
) {
    let started = Session::launch(launch).and_then(|mut session| {
        for point in points {
            session.add_breakpoint(point.clone())?;
        }
        Ok(session)
    });
    let mut session = match started {
        Ok(session) => session,
        Err(error) => {
            if let Ok(request) = requests.recv() {
                drop(request.reply.send(Event::Failed(error.to_string())));
            }
            return;
        }
    };
    while let Ok(request) = requests.recv() {
        let outcome = match request.command {
            Command::Resume => session.run(UNBOUNDED),
            Command::Step => session.step(),
        };
        let (event, over) = match outcome {
            Ok(Stop::Exited(code)) => (
                Event::Stopped {
                    stop: Stop::Exited(code),
                    instance: None,
                },
                true,
            ),
            Ok(stop) => {
                let instance = match session.local("p0") {
                    Local::Known(id) => Some(id),
                    Local::Unavailable => None,
                };
                (Event::Stopped { stop, instance }, false)
            }
            Err(error) => (Event::Failed(error.to_string()), true),
        };
        drop(request.reply.send(event));
        if over || ending.load(Ordering::Acquire) {
            break;
        }
    }
}
