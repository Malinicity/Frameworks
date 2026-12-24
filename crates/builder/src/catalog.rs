//! The catalog of one engine: asked of the engine itself, joined with what the
//! Rust binding offers of it, and kept on disk.
//!
//! It is made on request and never while a document is opened or searched. A
//! snapshot is published whole under a name that says which engine, binding
//! and reader it comes from; when making one fails, the last one stays.

mod binding;
mod defaults;
pub(crate) mod extensions;
mod extract;
mod manifest;
mod notes;
mod project;
#[cfg(test)]
mod tests;
mod types;

pub use project::{
    ProjectClasses, check_manifests, checked_classes, last_stored_classes, refresh_classes,
    stored_classes,
};

use crate::environment::{Engine, Private, last_words, supported};
use crate::json;
use crate::paths;
use crate::run::{Answer, Failure, capture};
use crate::store::StoreError;
use notes::Notes;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use visual::catalog::{Catalog, READER, read, write};

/// The version of the binding the exclusions are about.
const BINDING: &str = "0.5.6";
const FOLDER: &str = "catalog";
const EXTENSION: &str = "fwcatalog";
/// What comes before the version in the name an engine gives itself.
const PRODUCT: &str = "Godot Engine v";
/// What the engine calls the file it dumps its interface to.
const DUMP: &str = "extension_api.json";
/// How long the engine may take to describe itself.
const PATIENCE: Duration = Duration::from_secs(180);
/// The largest file that is read; the one of 4.8 has twelve million bytes.
const LARGEST: u64 = 128 << 20;

/// A catalog from disk.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub catalog: Catalog,
    /// Whether it is of the engine in use, and not of one used before.
    pub current: bool,
}

/// How the name of a snapshot of this build ends, after the digest of its engine.
fn suffix() -> String {
    ["-", BINDING, "-", READER, ".", EXTENSION].concat()
}

fn name(engine: &Engine) -> String {
    [engine.text(), suffix()].concat()
}

fn text(path: &Path) -> io::Result<String> {
    let mut held = String::new();
    let file = fs::File::open(path)?;
    if file.metadata()?.len() > LARGEST {
        return Err(io::Error::other("a file of the catalog is too large"));
    }
    file.take(LARGEST).read_to_string(&mut held)?;
    Ok(held)
}

/// Every stored snapshot, the newest first.
fn snapshots(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<_> = entries
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let ours = path.extension().is_some_and(|held| held == EXTENSION);
            let written = fs::metadata(&path).ok()?.modified().ok()?;
            ours.then_some((written, path))
        })
        .collect();
    found.sort_unstable();
    found.into_iter().rev().map(|(_, path)| path).collect()
}

/// The snapshot kept under `root`: the one of `engine`, or the last one when
/// there is none. One that does not read whole is not given.
pub fn stored(root: &Path, engine: Option<&Path>, cancel: &AtomicBool) -> Option<Snapshot> {
    let folder = root.join(FOLDER);
    let exact = Engine::capture(engine, cancel).ok();
    let exact = exact.map(|engine| folder.join(name(&engine)));
    if let Some(catalog) = exact.as_deref().and_then(open) {
        return Some(Snapshot {
            catalog,
            current: true,
        });
    }
    newest(snapshots(&folder), |_| true)
}

fn open(path: &Path) -> Option<Catalog> {
    read(&text(path).ok()?).ok()
}

/// The first of `paths` that reads whole and that `admits` takes. No engine vouches for it.
fn newest(
    paths: impl IntoIterator<Item = PathBuf>,
    admits: impl Fn(&Catalog) -> bool,
) -> Option<Snapshot> {
    let mut held = paths.into_iter().filter_map(|path| open(&path));
    let catalog = held.find(|catalog| admits(catalog))?;
    Some(Snapshot {
        catalog,
        current: false,
    })
}

/// Whether `engine`, as a catalog says what it was made by, is a stable 4.8.
fn compatible(engine: &str) -> bool {
    engine
        .strip_prefix(PRODUCT)
        .is_some_and(|version| supported(&version.replacen("-stable", ".stable", 1)))
}

/// The newest snapshot under `root` that this build reads and that is of a 4.8, found without
/// starting an engine or writing anything. It is never said to be of the engine in use.
pub fn last_stored(root: &Path, cancel: &AtomicBool) -> Option<Snapshot> {
    let going = || !cancel.load(Ordering::Acquire);
    let suffix = suffix();
    let ours = |path: &PathBuf| {
        let name = path.file_name().and_then(|name| name.to_str());
        let digest = name.and_then(|name| name.strip_suffix(suffix.as_str()));
        digest.is_some_and(|held| {
            !held.is_empty() && held.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
    };
    let paths = snapshots(&root.join(FOLDER)).into_iter().filter(ours);
    let found = newest(paths.take_while(|_| going()), |held| {
        compatible(held.engine())
    });
    found.filter(|_| going())
}

/// Run the engine in `dir`, its own folder, and wait for it to end.
fn ask(
    engine: &Engine,
    dir: &Path,
    args: &[&str],
    cancel: &AtomicBool,
) -> Result<Answer, StoreError> {
    let mut command = Command::new(&engine.path);
    command.current_dir(dir).arg("--headless").args(args);
    let answer = capture(command, cancel, PATIENCE)?;
    if answer.success {
        Ok(answer)
    } else {
        Err(StoreError::Rejected(last_words(&answer.stderr).to_owned()))
    }
}

/// Ask the engine for its interface and keep the result under `root`.
pub fn refresh(
    root: &Path,
    engine: Option<&Path>,
    cancel: &AtomicBool,
) -> Result<Catalog, StoreError> {
    let engine = Engine::capture(engine, cancel)?;
    let folder = root.join(FOLDER);
    fs::create_dir_all(&folder)?;
    let private = Private::new(&folder)?;
    let dir = private.path();
    let said = ask(&engine, dir, &["--dump-extension-api-with-docs"], cancel)?;
    let path = dir.join(DUMP);
    if !path.is_file() {
        return Err(StoreError::Rejected(last_words(&said.stderr).to_owned()));
    }
    let reference = dir.join("reference");
    fs::create_dir_all(&reference)?;
    ask(&engine, dir, &["--doctool", "reference"], cancel)?;
    let notes = Notes::under(&reference)?;
    let dump = text(&path)?;
    let dump = json::parse(&dump).ok_or(DAMAGED)?;
    let catalog = extract::catalog(&dump, &notes).ok_or(DAMAGED)?;
    if cancel.load(Ordering::Acquire) {
        return Err(Failure::Cancelled.into());
    }
    publish(&folder, dir, &name(&engine), &catalog)?;
    Ok(catalog)
}

const DAMAGED: StoreError =
    StoreError::Refused("the engine described itself in a way that is not known");

/// Put a snapshot in its place once it is written and reads back the same, and
/// leave only the one before it.
fn publish(folder: &Path, dir: &Path, name: &str, catalog: &Catalog) -> Result<(), StoreError> {
    let written = write(catalog);
    if read(&written).as_ref() != Ok(catalog) {
        return Err(StoreError::Refused("a catalog does not read back"));
    }
    let fresh = dir.join(name);
    fs::write(&fresh, written)?;
    fs::File::options().write(true).open(&fresh)?.sync_all()?;
    let place = folder.join(name);
    paths::rename(&fresh, &place)?;
    let others = snapshots(folder).into_iter().filter(|path| *path != place);
    for old in others.skip(1) {
        // One that cannot be removed only takes room.
        drop(fs::remove_file(old));
    }
    Ok(())
}
