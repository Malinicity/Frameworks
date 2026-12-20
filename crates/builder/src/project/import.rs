//! Letting Godot import a project it has never opened: until it has, a game
//! run from the project finds none of its pictures or sounds.

use crate::run::{Failure, capture, tail};
use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Long enough for a large project: its author can stop it before that.
const PATIENCE: Duration = Duration::from_secs(30 * 60);

/// Whether Godot has never imported the files of the project in `root`.
pub fn never_imported(root: &Path) -> bool {
    !root.join(".godot/imported").is_dir()
}

/// Have `engine` import the files of the project in `root`, until it ends or
/// `cancel` is set. Godot can crash as it quits, with the import done: it is
/// asked once more, which finishes what is left and otherwise does nothing.
pub fn import(engine: &Path, root: &Path, cancel: &AtomicBool) -> io::Result<()> {
    ask(engine, root, cancel).or_else(|_| ask(engine, root, cancel))
}

fn ask(engine: &Path, root: &Path, cancel: &AtomicBool) -> io::Result<()> {
    let mut command = Command::new(engine);
    command
        .args(["--headless", "--path"])
        .arg(root)
        .arg("--import");
    let refused =
        |why: &str| io::Error::other(["Godot could not import the project", why].concat());
    match capture(command, cancel, PATIENCE) {
        Ok(answer) if answer.success => Ok(()),
        Ok(answer) => Err(refused(&[":\n", &tail(&answer.stderr)].concat())),
        Err(Failure::Cancelled) => Err(refused(": it was stopped")),
        Err(Failure::Process(error)) => Err(refused(&[": ", &error.to_string()].concat())),
    }
}
