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
}

fn cargo() -> Command {
    match std::env::var_os("CARGO") {
        Some(program) => Command::new(program),
        None => Command::new("cargo"),
    }
}

/// Run `cargo` with `arguments` in `dir`, parsing its JSON stream.
///
/// Both streams are drained while the process runs, so a chatty build cannot
/// fill a pipe and stall. `cancel` is looked at between short waits; when it
/// is set the process is killed and reaped before this returns.
pub fn run(
    dir: &Path,
    target: &Path,
    arguments: &[&str],
    cancel: &AtomicBool,
) -> Result<Output, Failure> {
    let mut command = cargo();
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
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            report.line(&line);
        }
        report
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
            let _ = child.kill();
            let _ = child.wait();
            break Err(Failure::Cancelled);
        }
        match child.try_wait()? {
            Some(_) => break Ok(()),
            None => thread::sleep(Duration::from_millis(20)),
        }
    };
    let report = messages
        .join()
        .map_err(|_| io::Error::other("stream reader failed"))?;
    let stderr = errors
        .join()
        .map_err(|_| io::Error::other("stream reader failed"))?;
    outcome.map(|()| Output { report, stderr })
}
