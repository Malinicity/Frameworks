//! What scenes and resources said before a library that changed them.
//!
//! The files and the library they are for are not one transaction. So what
//! each file held is kept first, with which library the new text is for. A
//! stop in between leaves that record, and the next publication to the same
//! project finishes it or puts the files back.

use super::journal::{self, Change, SetResult};
use super::{Base, Disk, Expect, Fs as _, StoreError, disk, nonce, publish};
use builder::Edit;
use std::fs;
use std::path::{Path, PathBuf};

const HEADER: &str = "frameworks-migration 1";
const PLAN: &str = "plan";
/// What a record that needs nothing more is marked with.
const DONE: &str = "done";
/// The most of the record of what was changed that is read.
const LARGEST: usize = 32 << 20;

struct Kept {
    path: PathBuf,
    after: Base,
}

/// Files that were changed for a library that is not known to be published.
pub struct Pending {
    folder: PathBuf,
    /// What the library they were changed for offers.
    pub target: u64,
    files: Vec<Kept>,
}

fn line(path: &Path) -> Result<&str, StoreError> {
    match path.to_str() {
        Some(text) if !text.contains(['\n', '\r']) => Ok(text),
        _ => Err(StoreError::InvalidPath),
    }
}

fn write(file: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let file = super::resolve(file)?;
    publish(&Disk, &file, bytes, Expect::Absent)
        .map(|_| ())
        .map_err(|failed| failed.error)
}

fn parsed(folder: &Path, project: &Path) -> Option<Pending> {
    let text = Disk.read(&folder.join(PLAN), LARGEST).ok()?;
    let text = String::from_utf8(text).ok()?;
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) || lines.next().map(Path::new) != Some(project) {
        return None;
    }
    let target = lines.next()?.parse().ok()?;
    let mut files = Vec::new();
    while let Some(path) = lines.next() {
        let after = Base {
            length: lines.next()?.parse().ok()?,
            hash: lines.next()?.parse().ok()?,
        };
        files.push(Kept {
            path: PathBuf::from(path),
            after,
        });
    }
    Some(Pending {
        folder: folder.to_path_buf(),
        target,
        files,
    })
}

/// The records of `project` kept in `root` that are not settled.
pub fn pending(root: &Path, project: &Path) -> Vec<Pending> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let folders = entries.filter_map(|entry| Some(entry.ok()?.path()));
    let open = folders.filter(|folder| !folder.join(DONE).exists());
    open.filter_map(|folder| parsed(&folder, project)).collect()
}

/// Keep what each file of `edits` says now, under `root`.
pub fn keep(
    root: &Path,
    project: &Path,
    target: u64,
    edits: &[Edit],
) -> Result<Pending, StoreError> {
    let folder = root.join(nonce().to_string());
    fs::create_dir_all(&folder).map_err(|error| disk::classify(&error))?;
    let mut text = [HEADER, "\n", line(project)?, "\n", &target.to_string()].concat();
    let mut files = Vec::new();
    for (at, edit) in edits.iter().enumerate() {
        write(&folder.join(at.to_string()), edit.before.as_bytes())?;
        let after = Base::of(edit.after.as_bytes());
        text.extend(["\n", line(&edit.path)?]);
        text.extend(["\n", &after.length.to_string()]);
        text.extend(["\n", &after.hash.to_string()]);
        files.push(Kept {
            path: edit.path.clone(),
            after,
        });
    }
    text.push('\n');
    write(&folder.join(PLAN), text.as_bytes())?;
    Ok(Pending {
        folder,
        target,
        files,
    })
}

/// Replace all of `changes`, with the record of it in `journals`.
fn replace(journals: &Path, changes: &[Change]) -> Result<(), String> {
    let journals = fs::create_dir_all(journals)
        .map_err(|error| disk::classify(&error))
        .and_then(|()| super::resolve(journals))
        .map_err(|error| error.message())?;
    let (path, error) = match journal::publish(&Disk, &journals, changes) {
        SetResult::Committed(_) => return Ok(()),
        SetResult::Refused { path, error } | SetResult::Incomplete { path, error, .. } => {
            (path, error)
        }
    };
    Err([&super::display(&path), ": ", error.message()].concat())
}

/// Change every file of `edits`, if each still says what was shown.
pub fn change(journals: &Path, edits: &[Edit]) -> Result<(), String> {
    let mut changes = Vec::new();
    for edit in edits {
        let path = super::resolve(&edit.path).map_err(|error| error.message())?;
        changes.push(Change {
            path,
            bytes: edit.after.clone().into_bytes(),
            expect: Base::of(edit.before.as_bytes()),
        });
    }
    replace(journals, &changes)
}

impl Pending {
    /// Where what the files said is kept.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Nothing more has to be done about it. What it keeps stays.
    pub fn settle(&self) -> Result<(), StoreError> {
        write(&self.folder.join(DONE), b"")
    }

    /// Put back what the files said. One that says something else by now is
    /// left alone.
    pub fn undo(&self, journals: &Path) -> Result<(), String> {
        let mut changes = Vec::new();
        for (at, file) in self.files.iter().enumerate() {
            let held = Disk.read(&file.path, disk::most(&file.path));
            if !held.is_ok_and(|held| Base::of(&held) == file.after) {
                continue;
            }
            let bytes = Disk.read(&self.folder.join(at.to_string()), disk::most(&file.path));
            changes.push(Change {
                path: super::resolve(&file.path).map_err(|error| error.message())?,
                bytes: bytes.map_err(|error| error.to_string())?,
                expect: file.after,
            });
        }
        replace(journals, &changes)?;
        self.settle().map_err(|error| String::from(error.message()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::tests::Scratch;

    #[test]
    fn a_scene_as_large_as_one_that_is_read_is_changed_and_put_back()
    -> Result<(), Box<dyn std::error::Error>> {
        let scratch = Scratch::new()?;
        let path = scratch.file("large.tscn");
        let before = ["[gd_scene format=3]\n", &"A".repeat(40 << 20), "\n"].concat();
        let after = before.replace("format=3", "format=4");
        fs::write(&path, &before)?;
        let edits = [Edit {
            path: super::super::resolve(&path).map_err(|error| error.message())?,
            before: before.clone(),
            after: after.clone(),
        }];
        let journals = scratch.file("journals");
        let project = scratch.file("project");
        let kept =
            keep(&scratch.file("kept"), &project, 1, &edits).map_err(|error| error.message())?;
        change(&journals, &edits)?;
        assert!(fs::read_to_string(&path)? == after);
        kept.undo(&journals)?;
        assert!(fs::read_to_string(&path)? == before);
        Ok(())
    }
}
