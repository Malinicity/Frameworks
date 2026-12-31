//! Import the project before running it when it was never imported or a file
//! Godot imports changed since.

use super::files::project_files;
use super::import_defaults::embed_by_default;
use super::imported::{invalid_import, retry_invalid};
use crate::paths;
use crate::resource_tools::scratch;
use crate::run::{Failure, capture, tail};
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

/// Long enough for a large project: its author can stop it before that.
const PATIENCE: Duration = Duration::from_secs(30 * 60);
/// Kept in the cache of Godot, which goes when the imported files may have.
const READY: &str = "frameworks-import-ready";
const PROOF: &[u8] = b"Frameworks first import 2\n";
/// The record of the version that took an import with a broken file for done.
const OLD_PROOF: &[u8] = b"Frameworks first import 1\n";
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

/// The source files Godot 4.8 imports, each keeping a `.import` record beside it.
/// `.blend` is left out: it imports only where Blender is set up.
const SOURCES: [&str; 23] = [
    "png", "jpg", "jpeg", "webp", "svg", "bmp", "tga", "exr", "hdr", "wav", "ogg", "mp3", "ttf",
    "otf", "woff", "woff2", "fnt", "font", "glb", "gltf", "fbx", "dae", "obj",
];

/// The largest `.import` record that is read.
const LARGEST_RECORD: u64 = 1 << 20;

/// Whether the engine loads the file `name` of the project in `root` through what it made of
/// it, and that is not all there: the engine imports a file again when any file its record
/// names is gone. One it imports that has no record was never imported, and neither was one
/// whose record cannot be read.
pub(crate) fn unimported(root: &Path, name: &str) -> bool {
    match paths::read(&root.join([name, ".import"].concat()), LARGEST_RECORD) {
        Ok(Some(record)) => {
            let made = scratch::imported(&String::from_utf8_lossy(&record));
            !made.is_ok_and(|made| {
                !made.is_empty() && made.iter().all(|held| root.join(held).is_file())
            })
        }
        Ok(None) => {
            let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
            SOURCES.contains(&ending.to_ascii_lowercase().as_str())
        }
        Err(_) => true,
    }
}

/// Whether the project in `root` has to be imported before its game runs: it
/// never was, or a file Godot imports is new or changed since the last time.
pub fn import_due(root: &Path, cancel: &AtomicBool) -> io::Result<bool> {
    if never_imported(root) {
        return Ok(true);
    }
    let since = fs::metadata(root.join(".godot").join(READY))?.modified()?;
    for source in project_files(root, &SOURCES, cancel)? {
        let mut record = source.clone().into_os_string();
        record.push(".import");
        if !Path::new(&record).try_exists()? || fs::metadata(&source)?.modified()? > since {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What the files Godot imports are now: their paths, lengths and dates. An
/// import that failed is not worth asking for again until this changes.
pub fn import_mark(root: &Path, cancel: &AtomicBool) -> io::Result<u64> {
    let mut mark = DefaultHasher::new();
    for source in project_files(root, &SOURCES, cancel)? {
        let held = fs::metadata(&source)?;
        (source, held.len(), held.modified()?).hash(&mut mark);
    }
    Ok(mark.finish())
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

/// An argument the engine does not know. An editor build that cannot load the
/// project leaves editor mode and, given no argument of its own, says it has no
/// main scene in an alert window that `--headless` does not stop.
const NO_ALERT: &str = "--frameworks-no-alert";

/// Have `engine` import the files of the project in `root`, until it ends or
/// `cancel` is set. The record of an earlier import goes first: a failure or a
/// cut leaves none, so the next Run prepares the project again.
pub fn import(engine: &Path, root: &Path, cancel: &AtomicBool) -> io::Result<()> {
    stopped(cancel)?;
    if !root.join("project.godot").is_file() {
        return Err(refused(": there is no project.godot"));
    }
    crate::legacy::admit(root, cancel).map_err(io::Error::other)?;
    let cache = paths::descend(root, ".godot")
        .map_err(|error| refused(&[": ", &error.to_string()].concat()))?;
    let ready = cache.join(READY);
    if let Some(before) = paths::read(&ready, PROOF.len() as u64)? {
        if before != PROOF && before != OLD_PROOF {
            return Err(refused(": the import completion record is not recognized"));
        }
        paths::replace(&ready, &cache, Some(&before), None)?;
    }
    embed_by_default(root, &cache)?;
    let retried = retry_invalid(root, &cache, cancel)?;
    let started = SystemTime::now();
    let asked = asked_twice(engine, root, cancel);
    let restored = retried.restore(&cache);
    asked?;
    restored?;
    broken(root, cancel)?;
    stopped(cancel)?;
    paths::ordinary(&cache.join("imported"), true)
        .map_err(|error| refused(&[": ", &error.to_string()].concat()))?;
    paths::replace(&ready, &cache, None, Some(PROOF))?;
    // The record is dated when the import began: a file written while it ran is due.
    File::options()
        .write(true)
        .open(&ready)?
        .set_modified(started)
}

/// Godot can crash as it quits, with the import done: it is asked once more,
/// never after a Stop nor when it could not be started or supervised.
fn asked_twice(engine: &Path, root: &Path, cancel: &AtomicBool) -> io::Result<()> {
    if let Some(first) = ask(engine, root, cancel)? {
        broken(root, cancel)?;
        if let Some(second) = ask(engine, root, cancel)? {
            return Err(refused(&[":\n", &first, "\nAgain:\n", &second].concat()));
        }
    }
    Ok(())
}

/// Refuses when Godot left a file it could not import: it ends well all the same.
fn broken(root: &Path, cancel: &AtomicBool) -> io::Result<()> {
    match invalid_import(root, cancel) {
        Ok(None) => Ok(()),
        Ok(Some(file)) => Err(refused(
            &[": ", &file, " could not be imported; fix it and run again"].concat(),
        )),
        Err(error) if error.kind() == io::ErrorKind::InvalidData => Err(refused(
            &[
                ": the import record ",
                &error.to_string(),
                " is not readable",
            ]
            .concat(),
        )),
        Err(error) => Err(error),
    }
}

/// `None` when Godot ends well, what it said when it does not.
fn ask(engine: &Path, root: &Path, cancel: &AtomicBool) -> io::Result<Option<String>> {
    stopped(cancel)?;
    let mut command = Command::new(engine);
    command
        .args(["--headless", "--path"])
        .arg(root)
        .args(["--import", NO_ALERT]);
    match capture(command, cancel, PATIENCE) {
        Ok(answer) => {
            stopped(cancel)?;
            if let Some(line) = import_problem(&answer.stdout, &answer.stderr) {
                return Err(refused(&[": ", line].concat()));
            }
            if answer.success {
                return Ok(None);
            }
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

/// A line of what Godot said that tells a file was not imported, or that the
/// capture was cut: no success is read from a process whose words are missing.
fn import_problem<'a>(out: &'a str, err: &'a str) -> Option<&'a str> {
    err.lines().chain(out.lines()).map(str::trim).find(|line| {
        line.contains("ERROR: Error importing ")
            || line.contains("ERROR: Failed to import ")
            // The settings were not loaded: nothing was imported, however it ends.
            || (line.starts_with("ERROR:") && line.contains("/project.godot'"))
            || *line == "[stderr truncated]"
    })
}
