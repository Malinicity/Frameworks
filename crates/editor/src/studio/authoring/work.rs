//! The setup's work, done away from the interface on the values it was given.

use super::Msg;
use crate::studio::Message;
use crate::studio::build::spawn;
use builder::{CheckReport, Component, Failure, Purpose, Step, StoreError};
use compiler::{Generated, Input, compile};
use iced::Task;
use iced::futures::channel::mpsc;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The smallest program that shows a library was built, loaded and called.
const PROOF: &str = include_str!("proof.fwdoc");
const METHOD: &str = "probe";
const ANSWER: &str = "7";

/// The component a step installs.
pub(super) const fn installs(step: Step) -> Component {
    match step {
        Step::Toolchain => Component::Rust,
        Step::Dependencies => Component::Dependencies,
    }
}

/// The proof document compiled.
pub(in crate::studio) fn proof() -> Result<Generated, String> {
    let data = visual::document::decode(PROOF).map_err(|_| "the proof document")?;
    let authoring =
        visual::authoring::Authoring::restore(&data).map_err(|error| error.message().to_owned())?;
    Input::capture(&authoring, |_| None)
        .and_then(|input| compile(&input))
        .map_err(|refusal| refusal.to_string())
}

/// The engine chosen, else the one the environment names, else the installed one.
fn engine(chosen: Option<PathBuf>) -> Option<PathBuf> {
    // A variable that names nothing is still handed on, for the check to say so.
    chosen
        .or_else(|| std::env::var_os(crate::studio::run::project::ENGINE).map(PathBuf::from))
        .or_else(|| crate::studio::run::project::engine(None).ok())
}

/// The store error of a worker, as text.
fn said(error: StoreError) -> String {
    error.to_string()
}

pub(in crate::studio) struct Check {
    token: u64,
    root: PathBuf,
    engine: Option<PathBuf>,
    cancel: Arc<AtomicBool>,
}

impl Check {
    pub(super) fn new(
        token: u64,
        root: PathBuf,
        engine: Option<PathBuf>,
        cancel: Arc<AtomicBool>,
    ) -> Self {
        Self {
            token,
            root,
            engine,
            cancel,
        }
    }

    #[cfg(test)]
    pub(in crate::studio) const fn token(&self) -> u64 {
        self.token
    }

    pub(in crate::studio) fn run(self) -> Result<CheckReport, String> {
        let generated = proof()?;
        let engine = engine(self.engine);
        builder::check(
            Purpose::Build,
            engine.as_deref(),
            &self.root,
            Some(&generated),
            &self.cancel,
        )
        .map_err(|failure| match failure {
            Failure::Cancelled => String::from("the check was canceled"),
            Failure::Process(error) => error.to_string(),
        })
    }

    pub(super) fn spawn(self) -> Task<Message> {
        let token = self.token;
        spawn(
            move || self.run(),
            move |answer| {
                let answer = answer.map_err(str::to_owned).and_then(|held| held);
                Message::Authoring(Msg::Checked(token, Box::new(answer)))
            },
        )
    }
}

pub(in crate::studio) struct Proof {
    token: u64,
    root: PathBuf,
    engine: Option<PathBuf>,
    cancel: Arc<AtomicBool>,
}

impl Proof {
    pub(super) fn new(
        token: u64,
        root: PathBuf,
        engine: Option<PathBuf>,
        cancel: Arc<AtomicBool>,
    ) -> Self {
        Self {
            token,
            root,
            engine,
            cancel,
        }
    }

    pub(in crate::studio) fn run(self) -> Result<String, String> {
        let generated = proof()?;
        let engine = engine(self.engine).ok_or("no engine is configured")?;
        builder::prove(
            &self.root,
            &engine,
            &generated,
            METHOD,
            ANSWER,
            &self.cancel,
        )
        .map_err(said)
    }

    pub(super) fn spawn(self) -> Task<Message> {
        let token = self.token;
        spawn(
            move || self.run(),
            move |answer| {
                let answer = answer.map_err(str::to_owned).and_then(|held| held);
                Message::Authoring(Msg::Proven(token, answer))
            },
        )
    }
}

pub(in crate::studio) struct Install {
    token: u64,
    root: PathBuf,
    steps: Vec<Step>,
    cancel: Arc<AtomicBool>,
}

impl Install {
    pub(super) fn new(
        token: u64,
        root: PathBuf,
        steps: Vec<Step>,
        cancel: Arc<AtomicBool>,
    ) -> Self {
        Self {
            token,
            root,
            steps,
            cancel,
        }
    }

    #[cfg(test)]
    pub(in crate::studio) const fn token(&self) -> u64 {
        self.token
    }

    fn run(self, told: &mpsc::UnboundedSender<Msg>) -> Result<(), String> {
        let generated = proof()?;
        let token = self.token;
        for step in self.steps {
            drop(told.unbounded_send(Msg::Began(token, installs(step))));
            let mut line = |line: &str| {
                drop(told.unbounded_send(Msg::Said(token, line.to_owned())));
            };
            builder::set_up(step, &self.root, &generated, &self.cancel, &mut line).map_err(said)?;
        }
        Ok(())
    }

    /// Run the consented steps, telling each line as it is written and the end
    /// last.
    pub(super) fn spawn(self) -> Task<Message> {
        let (send, receive) = mpsc::unbounded();
        let token = self.token;
        let end = send.clone();
        let spawned = std::thread::Builder::new().spawn(move || {
            let outcome = self.run(&send);
            drop(end.unbounded_send(Msg::Installed(token, outcome)));
        });
        match spawned {
            Ok(_thread) => Task::run(receive, Message::Authoring),
            Err(error) => Task::done(Message::Authoring(Msg::Installed(
                token,
                Err(error.to_string()),
            ))),
        }
    }
}
