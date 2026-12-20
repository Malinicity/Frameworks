//! What a publication is about to do, written in its stage before the first
//! file moves, so that one cut off part way is put back by the next export.

use super::{BACKUPS, Entry, Moved, RECORD, Stamp, above, named, stamp, undo};
use crate::export::{ExportError, refused};
use crate::{manifest, paths};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// A name no file of a game can have.
const MOVES: &str = "moves.frameworks-export";
const HEADER: &str = "frameworks-export-moves 1";
const END: &str = "\nend\n";
const LIMIT: u64 = 16 << 20;

/// The folders of `target` that publishing `entries` would make, each before
/// the one that holds it.
pub(super) fn missing(target: &Path, entries: &[Entry]) -> io::Result<Vec<PathBuf>> {
    let mut held = BTreeSet::new();
    for entry in entries.iter().filter(|entry| entry.after.is_some()) {
        for folder in entry.relative.ancestors().skip(1) {
            if !folder.as_os_str().is_empty() && !paths::present(&target.join(folder))? {
                held.insert(folder.to_path_buf());
            }
        }
    }
    Ok(held.into_iter().rev().collect())
}

fn said(stamp: Option<Stamp>) -> String {
    match stamp {
        Some(held) => [held.size.to_string(), manifest::hex(held.sum)].join(":"),
        None => String::from("-"),
    }
}

/// The journal of a publication that runs, locked for as long as it does.
pub(super) struct Journal {
    path: PathBuf,
    lock: Option<File>,
}

impl Journal {
    pub(super) fn open(
        stage: &Path,
        entries: &[Entry],
        folders: &[PathBuf],
    ) -> Result<Self, ExportError> {
        let mut text = String::from(HEADER);
        let unnamed = || refused(&["A file of the game has no readable name"]);
        let written = |path: &Path| {
            let name = path.to_str().ok_or_else(unnamed)?;
            Ok::<_, ExportError>(name.replace('\\', "/"))
        };
        for folder in folders {
            text.extend(["\nfolder\t", &written(folder)?]);
        }
        for entry in entries {
            let name = written(&entry.relative)?;
            let (before, after) = (said(entry.before), said(entry.after));
            text.extend(["\nfile\t", &name, "\t", &before, "\t", &after]);
        }
        text.push_str(END);
        let path = stage.join(MOVES);
        let mut file = File::options().write(true).create_new(true).open(&path)?;
        file.try_lock()
            .map_err(|_| refused(&["Another export holds that folder"]))?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        Ok(Self {
            path,
            lock: Some(file),
        })
    }

    /// Nothing is left to put back. The name goes before the lock does.
    pub(super) fn close(&mut self) -> Result<(), ExportError> {
        paths::remove_file(&self.path)?;
        self.lock = None;
        Ok(())
    }
}

type Kept = (Vec<Entry>, Vec<PathBuf>);

fn stamped(text: &str) -> Option<Option<Stamp>> {
    if text == "-" {
        return Some(None);
    }
    let (size, sum) = text.split_once(':')?;
    Some(Some(Stamp {
        size: size.parse().ok()?,
        sum: manifest::digits(sum)?,
    }))
}

fn read(text: &str) -> Option<Kept> {
    let mut lines = text.strip_suffix(END)?.split('\n');
    if lines.next()? != HEADER {
        return None;
    }
    let plain = |name: &str| {
        let path: PathBuf = name.split('/').collect();
        paths::plain(&path).ok().map(|()| path)
    };
    let (mut entries, mut folders) = (Vec::new(), Vec::new());
    for line in lines {
        match *line.split('\t').collect::<Vec<_>>().as_slice() {
            ["folder", name] => folders.push(plain(name)?),
            ["file", name, before, after] => entries.push(Entry {
                relative: plain(name)?,
                before: stamped(before)?,
                after: stamped(after)?,
            }),
            _ => return None,
        }
    }
    Some((entries, folders))
}

/// Undo what the publication of `stage` left half done in `target`, when the
/// process that was making it ended.
fn put_back(stage: &Path, target: &Path) -> Result<(), ExportError> {
    let path = stage.join(MOVES);
    let mut file = match File::options().read(true).write(true).open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    // Locked: it still runs. Gone: it ended well while this was opening it.
    if file.try_lock().is_err() || !paths::present(&path)? {
        return Ok(());
    }
    let mut text = String::new();
    (&mut file).take(LIMIT).read_to_string(&mut text)?;
    // Cut off while it was being written: no file had moved yet.
    if !text.ends_with(END) {
        return Ok(());
    }
    let (entries, folders) = read(&text).ok_or_else(|| {
        refused(&[
            "What an earlier export left cannot be read: ",
            &named(&path),
        ])
    })?;
    let mut ledger = Vec::new();
    let mut lost = Vec::new();
    for entry in &entries {
        let to = target.join(&entry.relative);
        above(target, &entry.relative)?;
        let now = stamp(&to)?;
        if now == entry.before {
            continue;
        }
        let backup = stage.join(BACKUPS).join(&entry.relative);
        let saved = entry.before.is_some() && stamp(&backup)? == entry.before;
        let published = entry.after.is_some() && now == entry.after;
        if entry.before.is_some() && !saved {
            lost.push(["not restored: ", &named(&to)].concat());
        } else if saved || published {
            ledger.push(Moved {
                entry,
                saved,
                published,
            });
        }
    }
    let mut left = undo(stage, target, &ledger, &folders);
    left.append(&mut lost);
    if !left.is_empty() {
        return Err(refused(&[
            "An export here was cut off. What was there before is kept in ",
            &named(stage),
            ". Take what you need from it, remove it and export again.\n",
            &left.join("\n"),
        ]));
    }
    paths::remove_file(&path)?;
    drop(file);
    fs::remove_dir_all(stage)?;
    Ok(())
}

/// Put back every publication into `target` that was cut off.
pub(in crate::export) fn recover(target: &Path) -> Result<(), ExportError> {
    if !paths::present(target)? {
        return Ok(());
    }
    let prefix = [RECORD, "."].concat();
    for entry in fs::read_dir(target)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // A link to a folder is not a stage.
        if name.starts_with(&prefix) && name.ends_with(".tmp") && entry.file_type()?.is_dir() {
            put_back(&entry.path(), target)?;
        }
    }
    Ok(())
}
