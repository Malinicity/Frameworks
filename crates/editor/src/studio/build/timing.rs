//! How long the stages of a request take, written to the file that
//! `FRAMEWORKS_TIMINGS` names. Without the variable nothing is written.
//!
//! One row per stage, tab separated: the token of the request, the stage and
//! its microseconds, or `N/A` for a stage that did not happen. `work` runs from
//! admission to the answer of the worker, so it holds `compile`, `inspect`,
//! `prepare`, `cargo` and `proof`; the other stages do not overlap. A row of the stage
//! `end` says how the request ended.

use crate::studio::Studio;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;

/// The variable that names the file.
const FILE: &str = "FRAMEWORKS_TIMINGS";

/// The stage of the row that says how a request ended.
pub(in crate::studio) const END: &str = "end";

/// What the time of a request is told of.
#[derive(Clone, Copy)]
pub(in crate::studio) enum Timed {
    Capture,
    Deferred,
    Work,
    Compile,
    Inspect,
    Prepare,
    Cargo,
    Proof,
    Activate,
    Install,
    Launch,
}

impl Timed {
    pub(in crate::studio) const fn name(self) -> &'static str {
        match self {
            Self::Capture => "capture",
            Self::Deferred => "deferred",
            Self::Work => "work",
            Self::Compile => "compile",
            Self::Inspect => "inspect",
            Self::Prepare => "prepare",
            Self::Cargo => "cargo",
            Self::Proof => "proof",
            Self::Activate => "activate",
            Self::Install => "install",
            Self::Launch => "launch",
        }
    }
}

/// How a request ended.
#[derive(Clone, Copy)]
pub(in crate::studio) enum End {
    Canceled,
    Refused,
    Failed,
    Superseded,
    Compiled,
    Built,
    Uninstalled,
    NotStarted,
    Launched,
    NotLaunched,
}

impl End {
    pub(in crate::studio) const fn name(self) -> &'static str {
        match self {
            Self::Canceled => "canceled",
            Self::Refused => "refused",
            Self::Failed => "failed",
            Self::Superseded => "superseded",
            Self::Compiled => "compiled",
            Self::Built => "built",
            Self::Uninstalled => "uninstalled",
            Self::NotStarted => "not started",
            Self::Launched => "launched",
            Self::NotLaunched => "not launched",
        }
    }
}

pub(in crate::studio) struct Timings(pub(in crate::studio) Option<PathBuf>);

impl Timings {
    pub(super) fn from_environment() -> Self {
        Self(std::env::var_os(FILE).map(PathBuf::from))
    }

    fn row(&self, request: u64, stage: &str, value: &str) -> io::Result<()> {
        let Some(file) = &self.0 else {
            return Ok(());
        };
        let row = [&request.to_string(), "\t", stage, "\t", value, "\n"].concat();
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)?
            .write_all(row.as_bytes())
    }

    pub(super) fn stage(
        &self,
        request: u64,
        stage: Timed,
        spent: Option<Duration>,
    ) -> io::Result<()> {
        match spent {
            Some(spent) => self.row(request, stage.name(), &spent.as_micros().to_string()),
            None => self.row(request, stage.name(), "N/A"),
        }
    }

    pub(super) fn end(&self, request: u64, outcome: End) -> io::Result<()> {
        self.row(request, END, outcome.name())
    }
}

impl Studio {
    pub(in crate::studio) fn note_stage(
        &mut self,
        request: u64,
        stage: Timed,
        spent: Option<Duration>,
    ) {
        if self.build.timings.stage(request, stage, spent).is_err() {
            self.status = "The timings could not be written";
        }
    }

    pub(in crate::studio) fn note_end(&mut self, request: u64, outcome: End) {
        if self.build.timings.end(request, outcome).is_err() {
            self.status = "The timings could not be written";
        }
    }
}
