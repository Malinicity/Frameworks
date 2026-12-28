//! Doing one row of a batch and taking it back. A file is acted on only when it is the one the
//! batch prepared, told by its identity on the volume as well as by what it holds: two files with
//! the same bytes are two files.

use super::Batch;
use super::record::{FileRow, Intent, LIMIT, MoveRow, bounded, written};
use crate::storage::swap::exchange;
use crate::storage::{Base, nonce};
use builder::Row;
use std::fs::{self, File};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

/// A row that did not finish. `begun` says whether it changed anything, and so has to be looked
/// at when the batch is put back.
pub(super) struct Failed {
    pub begun: bool,
    pub why: io::Error,
}

impl Failed {
    pub(super) fn before(why: io::Error) -> Self {
        Self { begun: false, why }
    }

    pub(super) fn after(why: io::Error) -> Self {
        Self { begun: true, why }
    }
}

fn said(why: &str, name: &str) -> io::Error {
    io::Error::other([why, ": ", name].concat())
}

/// What a name leads to now.
struct Found {
    identity: (u64, u64),
    content: Base,
    bytes: Vec<u8>,
}

fn found(path: &Path) -> io::Result<Option<Found>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return Err(said("not an ordinary file", &path.to_string_lossy())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    }
    let mut file = File::open(path)?;
    let identity = builder::file_identity(&file)?;
    let mut bytes = Vec::new();
    (&mut file).take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(said(
            "a file is larger than it can be",
            &path.to_string_lossy(),
        ));
    }
    Ok(Some(Found {
        identity,
        content: Base::of(&bytes),
        bytes,
    }))
}

/// The file at `path`, when it holds `expected` and is the file `identity` says.
fn expected(path: &Path, bytes: &[u8], identity: Option<(u64, u64)>) -> io::Result<Found> {
    found(path)?
        .filter(|now| now.bytes == bytes && identity.is_none_or(|held| held == now.identity))
        .ok_or_else(|| said("changed by someone else", &path.to_string_lossy()))
}

/// Neither a rename nor a removal asks any right of the file itself, so a read-only one is
/// refused here.
fn writable(path: &Path) -> io::Result<()> {
    if fs::metadata(path)?.permissions().readonly() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

/// A name beside `path` that no other writer takes.
fn beside(path: &Path) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| said("not a file", &path.to_string_lossy()))?;
    let mut beside = name.to_owned();
    beside.push([".", &nonce().to_string(), ".frameworks.tmp"].concat());
    Ok(path.with_file_name(beside))
}

fn both(why: &io::Error, left: &io::Error, kept: &str) -> io::Error {
    said(&[why.to_string(), left.to_string()].join("; "), kept)
}

/// Remove the file at `path`, which must hold `before`. It is taken to a name of its own first,
/// so that what is removed is what was looked at.
pub(super) fn removed(path: &Path, before: &[u8]) -> io::Result<()> {
    expected(path, before, None)?;
    writable(path)?;
    let aside = beside(path)?;
    fs::rename(path, &aside)?;
    let Err(why) = expected(&aside, before, None) else {
        return fs::remove_file(&aside);
    };
    // Given back without replacing what may have taken its name meanwhile.
    match fs::hard_link(&aside, path).and_then(|()| fs::remove_file(&aside)) {
        Ok(()) => Err(why),
        Err(left) => Err(both(&why, &left, "kept aside")),
    }
}

/// Put `bytes` in the file at `path`, which must hold `before`. Staged beside it, exchanged with
/// it in one step, and what was displaced looked at.
pub(super) fn replaced(
    path: &Path,
    before: &[u8],
    identity: Option<(u64, u64)>,
    bytes: &[u8],
) -> Result<(), Failed> {
    expected(path, before, identity).map_err(Failed::before)?;
    writable(path).map_err(Failed::before)?;
    let staged = beside(path).map_err(Failed::before)?;
    written(&staged, bytes).map_err(Failed::before)?;
    let dropped = |why: io::Error| match fs::remove_file(&staged) {
        Ok(()) => Failed::before(why),
        Err(left) => Failed::before(both(&why, &left, "staging kept")),
    };
    // The new file takes the permissions of the one it replaces.
    fs::metadata(path)
        .and_then(|found| fs::set_permissions(&staged, found.permissions()))
        .and_then(|()| exchange(&staged, path))
        .map_err(dropped)?;
    if let Err(why) = expected(&staged, before, identity) {
        return Err(match exchange(&staged, path) {
            Ok(()) => dropped(why),
            Err(left) => Failed::after(both(&why, &left, "staging kept")),
        });
    }
    fs::remove_file(&staged).map_err(Failed::after)?;
    expected(path, bytes, None).map(drop).map_err(Failed::after)
}

/// Whether what was found is the file a move row speaks of.
fn moved(now: &Found, row: &MoveRow, other: Option<Base>) -> bool {
    row.identity.is_none_or(|held| held == now.identity)
        && (now.content == row.content || Some(now.content) == other)
}

/// Give a file its new name without ever replacing a file at that name: the file gets the second
/// name first, and the first is removed once both are seen to be that one file.
fn renamed(from: &Path, to: &Path, row: &MoveRow, other: Option<Base>) -> Result<(), Failed> {
    let name = || from.to_string_lossy();
    let held = found(from)
        .map_err(Failed::before)?
        .filter(|now| moved(now, row, other))
        .ok_or_else(|| Failed::before(said("changed by someone else", &name())))?;
    fs::hard_link(from, to).map_err(Failed::before)?;
    for path in [from, to] {
        let now = found(path).map_err(Failed::after)?;
        if now.is_none_or(|now| now.identity != held.identity) {
            return Err(Failed::after(said(
                "the two names are not one file",
                &name(),
            )));
        }
    }
    fs::remove_file(from).map_err(Failed::after)
}

/// What the file a batch writes before moving it held before.
fn written_first(intent: &Intent, row: &Row) -> Option<Base> {
    let held = intent.files.iter().find(|held| held.path == row.from);
    held.map(|held| Base::of(&held.before))
}

fn replace_row(project: &Path, held: &FileRow) -> Result<(), Failed> {
    let path = builder::contained(project, &held.path).map_err(Failed::before)?;
    let after = held.after.as_deref();
    let after = after.ok_or_else(|| Failed::before(said("nothing to write", &held.path)))?;
    replaced(&path, &held.before, held.identity, after)
}

fn move_row(project: &Path, intent: &Intent, held: &MoveRow) -> Result<(), Failed> {
    // A file the batch just wrote is not the one the plan looked at.
    if written_first(intent, &held.row).is_none() {
        builder::ready(project, &held.row).map_err(|why| Failed::before(io::Error::other(why)))?;
    }
    let from = builder::contained(project, &held.row.from).map_err(Failed::before)?;
    let to = builder::contained(project, &held.row.to).map_err(Failed::before)?;
    renamed(&from, &to, held, None)
}

/// The plan is looked at again: nothing is done when a file is no longer what the tool saw.
pub(super) fn preflight(project: &Path, batch: &Batch) -> Result<(), String> {
    // A file that appeared beside one that moves, or names one, is not missed.
    if !batch.pairs.is_empty() {
        let cancel = std::sync::atomic::AtomicBool::new(false);
        // What the batch writes may name a file that moves; nothing else may.
        let rewritten = batch.files.iter().map(|held| held.path.clone());
        let rewritten: Vec<_> = rewritten.collect();
        let mut now = builder::Row::planned(project, &batch.pairs, &rewritten, &cancel)?;
        let mut held = batch.moves.clone();
        now.sort_by(|a, b| a.from.cmp(&b.from));
        held.sort_by(|a, b| a.from.cmp(&b.from));
        if now != held {
            return Err(String::from(
                "The files changed since the plan. Run it again",
            ));
        }
    }
    if let Some(path) = changed(project, batch)? {
        return Err([path, " changed since the tool looked at it. Run it again"].concat());
    }
    for row in &batch.moves {
        builder::ready(project, row)?;
    }
    Ok(())
}

/// The first file of the batch that no longer holds what it was looked at with; one
/// that was taken away is changed too.
pub fn changed<'a>(project: &Path, batch: &'a Batch) -> Result<Option<&'a str>, String> {
    for held in &batch.files {
        let path = builder::contained(project, &held.path).map_err(|error| error.to_string())?;
        match bounded(&path, LIMIT) {
            Ok(now) if now == held.before => {}
            Ok(_) => return Ok(Some(&held.path)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Some(&held.path)),
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(None)
}

/// Do the row at `index`: the files first, then the moves.
pub(super) fn forward(project: &Path, intent: &Intent, index: usize) -> Result<(), Failed> {
    match intent.files.get(index) {
        Some(held) => replace_row(project, held),
        None => {
            let held = intent.moves.get(index - intent.files.len());
            held.map_or(Ok(()), |held| move_row(project, intent, held))
        }
    }
}

/// Put a written or removed file back, when it is as the batch left it.
fn rewrite(project: &Path, held: &FileRow) -> io::Result<()> {
    let path = builder::contained(project, &held.path)?;
    let now = found(&path)?.map(|now| now.bytes);
    match (now, &held.after) {
        (Some(now), _) if now == held.before => Ok(()),
        (Some(now), Some(after)) if now == *after => {
            replaced(&path, after, None, &held.before).map_err(|failed| failed.why)
        }
        (None, None) => {
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)?;
            }
            written(&path, &held.before)
        }
        _ => Err(said("changed by someone else", &held.path)),
    }
}

/// Take a move back by what the two names lead to: nothing when only the old one does, the new
/// name removed when both are the file that moved, the file returned when only the new one does.
/// Anything else is left as it is.
fn unmove(project: &Path, intent: &Intent, held: &MoveRow) -> io::Result<()> {
    let from = builder::contained(project, &held.row.from)?;
    let to = builder::contained(project, &held.row.to)?;
    let other = written_first(intent, &held.row);
    let ours = |now: &Found| moved(now, held, other);
    match (found(&from)?, found(&to)?) {
        (Some(first), None) if ours(&first) => Ok(()),
        (Some(first), Some(second)) if first.identity == second.identity && ours(&second) => {
            drop((first, second));
            fs::remove_file(&to)
        }
        (None, Some(second)) if ours(&second) => {
            drop(second);
            renamed(&to, &from, held, other).map_err(|failed| failed.why)
        }
        (None, None) => Err(said("the file is gone", &held.row.from)),
        _ => Err(said("not the file that moved", &held.row.to)),
    }
}

/// Put back the first `done` rows, last first. What cannot be settled is listed.
pub(super) fn put_back(project: &Path, intent: &Intent, done: usize) -> Vec<String> {
    let mut left = Vec::new();
    for index in (0..done).rev() {
        match intent.files.get(index) {
            Some(held) => {
                if let Err(why) = rewrite(project, held) {
                    left.push([&held.path, ": ", &why.to_string()].concat());
                }
            }
            None => {
                let Some(held) = intent.moves.get(index - intent.files.len()) else {
                    continue;
                };
                if let Err(why) = unmove(project, intent, held) {
                    let row = &held.row;
                    left.push([&row.to, " → ", &row.from, ": ", &why.to_string()].concat());
                }
            }
        }
    }
    left
}
