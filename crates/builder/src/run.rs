//! Cargo as a subprocess that can be cancelled and never blocks on a pipe.

use crate::report::Report;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

#[derive(Debug)]
pub enum Failure {
    /// Cargo could not be started or waited for.
    Process(io::Error),
    /// The request was cancelled before Cargo finished.
    Cancelled,
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Process(error)
    }
}

/// What Cargo wrote on the stream that is not JSON, kept for the user when a
/// build fails before rustc produces any message of its own.
pub struct Output {
    pub report: Report,
    pub stderr: String,
    /// Whether the process itself exited successfully. A build counts only
    /// when this, the structured `build-finished` message and the artifact
    /// agree.
    pub exited: bool,
}

fn cargo() -> Command {
    match std::env::var_os("CARGO") {
        Some(program) => Command::new(program),
        None => Command::new("cargo"),
    }
}

/// Run `cargo` with `arguments` in `dir`, parsing its JSON stream. `engine`,
/// when given, is the executable the engine bindings are generated from:
/// it stands in for the environment variable that otherwise names it.
///
/// Both streams are drained while the process runs, so a chatty build cannot
/// fill a pipe and stall. `cancel` is looked at between short waits; when it
/// is set the process is killed and reaped before this returns.
pub fn run(
    dir: &Path,
    target: &Path,
    arguments: &[&str],
    engine: Option<&Path>,
    cancel: &AtomicBool,
) -> Result<Output, Failure> {
    let mut command = cargo();
    if let Some(engine) = engine {
        command.env(crate::environment::ENGINE, engine);
    }
    command
        .args(arguments)
        .current_dir(dir)
        .env("CARGO_TARGET_DIR", target)
        .env("CARGO_TERM_COLOR", "never")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("no stdout"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("no stderr"))?;
    let messages = thread::spawn(move || {
        let mut report = Report::default();
        for line in BufReader::new(stdout).lines() {
            report.line(&line?);
        }
        Ok::<Report, io::Error>(report)
    });
    let errors = thread::spawn(move || {
        let mut text = String::new();
        if let Err(error) = BufReader::new(stderr).read_to_string(&mut text) {
            text.push_str(&error.to_string());
        }
        text
    });
    let outcome = loop {
        if cancel.load(Ordering::Acquire) {
            // A process that already ended cannot be killed, and needs no kill; one
            // that is still running after a refused kill is not canceled, and the
            // build says so instead of claiming it.
            if let Err(error) = child.kill()
                && child.try_wait()?.is_none()
            {
                return Err(error.into());
            }
            child.wait()?;
            break Err(Failure::Cancelled);
        }
        match child.try_wait()? {
            Some(status) => break Ok(status.success()),
            None => thread::sleep(Duration::from_millis(20)),
        }
    };
    let report = messages
        .join()
        .map_err(|_| io::Error::other("stream reader failed"))??;
    let stderr = errors
        .join()
        .map_err(|_| io::Error::other("stream reader failed"))?;
    outcome.map(|exited| Output {
        report,
        stderr,
        exited,
    })
}
