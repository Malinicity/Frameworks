//! The engine run that writes input events: a temporary project of this
//! program's own, holding only the node `FrameworksInput` of the development
//! library. Nothing of the user's project is loaded or run.

use super::InputEvent;
use crate::development::{self, PROJECT};
use crate::paths;
use crate::run::{Failure, capture, tail};
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// How long the engine may take to start and answer.
const PATIENCE: Duration = Duration::from_secs(60);
const LARGEST: u64 = 4 << 20;
/// The most events one run writes.
const EVENTS: usize = 1024;
const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Run\" type=\"FrameworksInput\"]\n";
const REQUEST: &str = "frameworks_input_request.txt";
const ANSWER: &str = "frameworks_input_answer.txt";
/// Ends the answer to one line of the request.
const RECORD: char = '\u{1e}';

fn exchange(
    engine: &Path,
    scratch: &Path,
    request: &[String],
    cancel: &AtomicBool,
) -> io::Result<Vec<String>> {
    paths::new_file(&scratch.join("project.godot"), PROJECT.as_bytes())?;
    paths::new_file(&scratch.join("run.tscn"), SCENE.as_bytes())?;
    paths::new_file(&scratch.join(REQUEST), request.join("\n").as_bytes())?;
    development::add_development(scratch, &[]).map_err(io::Error::other)?;
    let mut command = Command::new(engine);
    command.args(["--headless", "--path"]).arg(scratch);
    let ran = capture(command, cancel, PATIENCE).map_err(|failure| match failure {
        Failure::Cancelled => io::Error::new(io::ErrorKind::Interrupted, "cancelled"),
        Failure::Process(error) => error,
    })?;
    let said = [ran.stdout.as_str(), "\n", &ran.stderr].concat();
    let failed = said
        .lines()
        .any(|line| line.trim_start().starts_with("ERROR:"));
    let answer = paths::read(&scratch.join(ANSWER), LARGEST)?;
    let answer = answer.and_then(|held| String::from_utf8(held).ok());
    let records = answer.filter(|_| ran.success && !failed).map(|held| {
        let records = held.split_terminator(RECORD);
        records.map(String::from).collect::<Vec<_>>()
    });
    let records = records.filter(|held| held.len() == request.len());
    records.ok_or_else(|| {
        let why = ["the engine did not answer: ", &tail(&said)].concat();
        io::Error::other(why)
    })
}

/// Run one exchange in a temporary project under `root`, removed afterwards.
fn run(
    engine: &Path,
    root: &Path,
    request: &[String],
    cancel: &AtomicBool,
) -> io::Result<Vec<String>> {
    fs::create_dir_all(root)?;
    let scratch = paths::sibling(&root.join("input"))?;
    fs::create_dir(&scratch)?;
    let outcome = exchange(engine, &scratch, request, cancel);
    cleared(&scratch, outcome)
}

/// Remove the temporary project. The outcome of the run stands whether or not
/// its files go: a scanner can still hold the copy of the library.
pub(super) fn cleared<T>(scratch: &Path, outcome: io::Result<T>) -> io::Result<T> {
    if let Err(error) = fs::remove_dir_all(scratch) {
        let error = paths::told(error, "remove", &[scratch]);
        paths::tell("a temporary project stays", &error);
    }
    outcome
}

/// The text the engine writes for each of `events`.
pub(super) fn serialize(
    engine: &Path,
    root: &Path,
    events: &[InputEvent],
    cancel: &AtomicBool,
) -> io::Result<Vec<String>> {
    if events.len() > EVENTS {
        let why = "Too many input events for one change";
        return Err(io::Error::new(io::ErrorKind::InvalidInput, why));
    }
    let asked: Vec<String> = events.iter().map(|event| event.asked()).collect();
    let written = run(engine, root, &asked, cancel)?;
    Ok(written
        .iter()
        .map(|held| String::from(held.trim()))
        .collect())
}
