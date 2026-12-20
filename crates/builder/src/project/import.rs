//! Prepare the project before running it when its first import has not finished.

use crate::paths;
use crate::run::{Failure, capture, tail};
use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Long enough for a large project: its author can stop it before that.
const PATIENCE: Duration = Duration::from_secs(30 * 60);
/// Kept in the cache of Godot, which goes when the imported files may have.
const READY: &str = "frameworks-import-ready";
const PROOF: &[u8] = b"Frameworks first import 1\n";
const STOPPED: &str = "Godot could not import the project: it was stopped";

/// Whether Frameworks has not seen an import of the project in `root` end
/// well. The folder Godot makes for the imported files says nothing of that.
pub fn never_imported(root: &Path) -> bool {
    let cache = root.join(".godot");
    paths::ordinary(&cache, true).is_err()
        || paths::ordinary(&cache.join("imported"), true).is_err()
        || !matches!(
            paths::read(&cache.join(READY), PROOF.len() as u64),
            Ok(Some(held)) if held == PROOF
        )
}

fn stopped(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Acquire) {
        Err(io::Error::new(io::ErrorKind::Interrupted, STOPPED))
    } else {
        Ok(())
    }
}

fn refused(why: &str) -> io::Error {
    io::Error::other(["Godot could not import the project", why].concat())
}

/// Have `engine` import the files of the project in `root`, until it ends or
/// `cancel` is set. The record of an earlier import goes first: a failure or a
/// cut leaves none, so the next Run prepares the project again.
pub fn import(engine: &Path, root: &Path, cancel: &AtomicBool) -> io::Result<()> {
    stopped(cancel)?;
    let cache = paths::descend(root, ".godot")
        .map_err(|error| refused(&[": ", &error.to_string()].concat()))?;
    let ready = cache.join(READY);
    if let Some(before) = paths::read(&ready, PROOF.len() as u64)? {
        if before != PROOF {
            return Err(refused(": the import completion record is not recognized"));
        }
        paths::replace(&ready, &cache, Some(PROOF), None)?;
    }
    // Godot can crash as it quits, with the import done: it is asked once more,
    // never after a Stop nor when it could not be started or supervised.
    if let Some(first) = ask(engine, root, cancel)?
        && let Some(second) = ask(engine, root, cancel)?
    {
        return Err(refused(&[":\n", &first, "\nAgain:\n", &second].concat()));
    }
    stopped(cancel)?;
    paths::ordinary(&cache.join("imported"), true)
        .map_err(|error| refused(&[": ", &error.to_string()].concat()))?;
    paths::replace(&ready, &cache, None, Some(PROOF))
}

/// `None` when Godot ends well, what it said when it does not.
fn ask(engine: &Path, root: &Path, cancel: &AtomicBool) -> io::Result<Option<String>> {
    stopped(cancel)?;
    let mut command = Command::new(engine);
    command
        .args(["--headless", "--path"])
        .arg(root)
        .arg("--import");
    match capture(command, cancel, PATIENCE) {
        Ok(answer) if answer.success => Ok(None),
        Ok(answer) => {
            let why = if !answer.stderr.trim().is_empty() {
                tail(&answer.stderr)
            } else if !answer.stdout.trim().is_empty() {
                tail(&answer.stdout)
            } else {
                String::from("Godot exited unsuccessfully without output")
            };
            Ok(Some(why))
        }
        Err(Failure::Cancelled) => Err(io::Error::new(io::ErrorKind::Interrupted, STOPPED)),
        Err(Failure::Process(error)) => Err(refused(&[": ", &error.to_string()].concat())),
    }
}
