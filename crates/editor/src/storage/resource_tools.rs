//! Publishing what a tool proposed, and taking it back. A batch is files that hold other bytes
//! and files that change their names, done in the order of the plan. Before the first row is done
//! the whole plan is written under the state of Frameworks, with the bytes of both sides, so that
//! an interruption can be told from a finished batch and put back. One process at a time changes
//! the files of a project. Nothing here claims that the file system does a batch atomically: a row
//! is checked before and after it is done, and what cannot be settled is left as it is, with the
//! copies, for the author.

mod aside;
mod legacy;
mod record;
mod rows;

pub use aside::{Aside, set_aside, unrecognised};
pub use legacy::remove_legacy;

use super::journal::{self, Claim};
use super::{Base, Disk, StoreError, classify, manifest, nonce};
use builder::{Replace, Row};
use record::{COMMITTED, FileRow, Intent, MoveRow, PENDING, Read, STATE};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

const FOLDER: &str = "resource-intent";
/// The record an earlier version kept, one for all projects.
const EARLIER: &str = "batch";
/// What the author is told when the state of the files cannot be settled.
pub const RECOVERY: &str = "Recovery required";
const BUSY: &str = "Another window is changing the files of this project";

/// What a tool proposed, as this editor keeps and applies it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Batch {
    pub files: Vec<Replace>,
    /// The files that move, with those beside each, and the primary ones as they were asked.
    pub moves: Vec<Row>,
    pub pairs: Vec<(String, String)>,
}

impl Batch {
    /// The same batch done the other way: what was written is put back, and what moved returns,
    /// the last row first.
    pub fn inverse(&self) -> Self {
        let files = self.files.iter().rev().map(|held| Replace {
            path: held.path.clone(),
            before: held.after.clone(),
            after: held.before.clone(),
        });
        Self {
            files: files.collect(),
            moves: self.moves.iter().rev().map(Row::reversed).collect(),
            pairs: self
                .pairs
                .iter()
                .rev()
                .map(|(from, to)| (to.clone(), from.clone()))
                .collect(),
        }
    }
}

/// The step a batch is at, for a test to stop it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Before(usize),
    After(usize),
    /// Every row is done and the batch is not yet marked as finished.
    Commit,
    /// The batch is finished and its record is still there.
    Cleanup,
}

/// What admission of a project found of an earlier change of its files.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Recovery {
    Clean,
    /// An unfinished change was put back.
    Reversed,
    /// A finished change only had to be cleared.
    Finished,
    /// The files are settled and the record could not be removed yet.
    Uncleared(StoreError),
    /// Files were kept as they are; nothing may write in the project until it is settled.
    Conflict(Vec<String>),
}

impl Recovery {
    /// Why nothing may write in the project, when something is left to the author.
    pub fn blocks(&self) -> Option<String> {
        let Self::Conflict(left) = self else {
            return None;
        };
        Some([RECOVERY, "; files preserved at:\n", &left.join("\n")].concat())
    }
}

fn canonical(project: &Path) -> Result<String, StoreError> {
    let found = fs::canonicalize(project).map_err(|error| classify(&error))?;
    found
        .to_str()
        .map(str::to_owned)
        .ok_or(StoreError::InvalidPath)
}

fn exists(path: &Path) -> Result<bool, StoreError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(classify(&error)),
    }
}

/// What the records of the project that `canonical` named go by.
fn key_of(named: &str) -> String {
    Base::of(named.to_lowercase().as_bytes()).hash.to_string()
}

fn batch_in(folder: &Path, key: &str) -> PathBuf {
    folder.join([key, ".batch"].concat())
}

/// Whether admitting the project `named` acts on the record of an earlier version.
fn earlier_concerns(earlier: &Path, named: &str) -> Result<bool, StoreError> {
    if !exists(earlier)? {
        return Ok(false);
    }
    // The record of an earlier version names its project in its first lines.
    let finished = marker(earlier).is_ok_and(|held| held == COMMITTED.as_bytes());
    Ok(finished || canonical(&record::first_project(earlier)?).is_ok_and(|p| p == named))
}

/// Whether there is a record that admitting `project` would settle. Unlike
/// admission it takes no writer, creates nothing and changes nothing.
pub fn recorded(state: &Path, project: &Path) -> Result<bool, StoreError> {
    let folder = state.join(FOLDER);
    if !exists(&folder)? {
        return Ok(false);
    }
    let named = canonical(project)?;
    Ok(exists(&batch_in(&folder, &key_of(&named)))?
        || earlier_concerns(&folder.join(EARLIER), &named)?)
}

/// The marker of the record in `dir`.
fn marker(dir: &Path) -> Result<Vec<u8>, StoreError> {
    record::bounded(&dir.join(STATE), 64).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => StoreError::Damaged,
        _ => classify(&error),
    })
}

/// Why nothing may write in the project, told with where the records are.
fn refusal(state: &Path, error: StoreError) -> String {
    if error == StoreError::Busy {
        return String::from(BUSY);
    }
    [
        RECOVERY,
        ": the record of an earlier change cannot be acted on. ",
        error.message(),
        " It is kept at ",
        &state.join(FOLDER).to_string_lossy(),
    ]
    .concat()
}

/// The one writer of a project's files, for as long as this value lives.
struct Guard {
    folder: PathBuf,
    /// The project as it was named, under which the rows are done.
    root: PathBuf,
    project: String,
    key: String,
    origin: String,
    _claim: Claim,
}

impl Guard {
    fn take(state: &Path, project: &Path) -> Result<Self, StoreError> {
        let folder = state.join(FOLDER);
        fs::create_dir_all(&folder).map_err(|error| classify(&error))?;
        let named = canonical(project)?;
        let key = key_of(&named);
        let claim = Claim::of(&folder.join(&key))?.ok_or(StoreError::Busy)?;
        Ok(Self {
            origin: journal::origin(&Disk, &folder)?,
            root: project.to_path_buf(),
            project: named,
            folder,
            key,
            _claim: claim,
        })
    }

    /// The writer of a project whose earlier changes are all settled.
    fn writing(state: &Path, project: &Path) -> Result<Self, String> {
        let said = |error| refusal(state, error);
        let guard = Self::take(state, project).map_err(said)?;
        match guard.settle().map_err(said)? {
            Recovery::Uncleared(error) => Err([
                "The record of a finished change could not be removed. ",
                error.message(),
            ]
            .concat()),
            other => other.blocks().map_or(Ok(guard), Err),
        }
    }

    fn batch(&self) -> PathBuf {
        batch_in(&self.folder, &self.key)
    }

    /// Remove what is left of records that never were published or are already settled.
    fn sweep(&self) {
        let own = [
            [&self.key, ".staging-"].concat(),
            [&self.key, ".done-"].concat(),
        ];
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if own.iter().any(|start| name.starts_with(start.as_str())) {
                // What stays is tried again at the next admission.
                drop(fs::remove_dir_all(entry.path()));
            }
        }
    }

    fn publish(&self, intent: &Intent) -> io::Result<PathBuf> {
        let place = (self.folder.as_path(), self.key.as_str());
        record::publish(place, (&self.origin, &self.project), intent)
    }

    /// Drop a settled record: out of its name first, so that half of it is never read.
    fn discard(&self, dir: &Path) -> io::Result<()> {
        let done = [&self.key, ".done-", &nonce().to_string()].concat();
        let done = self.folder.join(done);
        fs::rename(dir, &done)?;
        // What cannot be removed now is swept at the next admission.
        drop(fs::remove_dir_all(done));
        Ok(())
    }

    fn cleared(&self, dir: &Path, how: Recovery) -> Recovery {
        match self.discard(dir) {
            Ok(()) => how,
            Err(error) => Recovery::Uncleared(classify(&error)),
        }
    }

    /// What is said of a change that failed, after putting back left `left`.
    fn reversed(&self, dir: &Path, why: String, left: Vec<String>) -> String {
        if left.is_empty() {
            // A record that stays says only what is already so.
            drop(self.discard(dir));
            return [&why, "\nAll completed changes were reversed."].concat();
        }
        [
            &why,
            "\n",
            RECOVERY,
            "; files preserved at:\n",
            &left.join("\n"),
            "\ncopies of the files before and after: ",
            &dir.to_string_lossy(),
        ]
        .concat()
    }

    /// Settle the record in `dir`: clear it when the change finished, put the files back when it
    /// did not.
    fn handle(&self, dir: &Path) -> Result<Recovery, StoreError> {
        let held = marker(dir)?;
        if held == COMMITTED.as_bytes() {
            return Ok(self.cleared(dir, Recovery::Finished));
        }
        if held != PENDING.as_bytes() {
            return Err(StoreError::Damaged);
        }
        let named = (self.origin.as_str(), self.project.as_str());
        let mut left = match record::read(dir, &self.root, named)? {
            Read::Known(intent) => {
                let rows = intent.files.len() + intent.moves.len();
                rows::put_back(&self.root, &intent, rows)
            }
            Read::Ambiguous => vec![String::from(
                "an earlier record moves a file with a space in its name, and where its line \
                 splits cannot be known: restore it by hand",
            )],
            Read::Foreign => vec![String::from(
                "a record that this editor did not write for this project",
            )],
        };
        if left.is_empty() {
            return Ok(self.cleared(dir, Recovery::Reversed));
        }
        left.push(
            [
                "copies of the files before and after: ",
                &dir.to_string_lossy(),
            ]
            .concat(),
        );
        Ok(Recovery::Conflict(left))
    }

    fn settle(&self) -> Result<Recovery, StoreError> {
        self.sweep();
        let earlier = self.folder.join(EARLIER);
        let mut found = Recovery::Clean;
        if earlier_concerns(&earlier, &self.project)? {
            found = self.handle(&earlier)?;
            if found.blocks().is_some() {
                return Ok(found);
            }
        }
        let dir = self.batch();
        if exists(&dir)? {
            self.handle(&dir)
        } else {
            Ok(found)
        }
    }

    /// The rows of `batch`, with which file each is and what it holds now. A new
    /// batch never touches a project manifest; recovery of an old one does not
    /// pass through here.
    fn prepare(&self, batch: &Batch) -> io::Result<Intent> {
        let edited = batch.files.iter().map(|held| held.path.as_str());
        let moved = batch.moves.iter();
        let moved = moved.flat_map(|row| [row.from.as_str(), row.to.as_str()]);
        if let Some(path) = edited
            .chain(moved)
            .find(|path| manifest::takes_suffix(path.as_bytes()))
        {
            return Err(io::Error::other(
                [
                    path,
                    ": project manifests are managed by the editor, not by Resource Tools",
                ]
                .concat(),
            ));
        }
        let identity = |relative: &str| {
            let path = builder::contained(&self.root, relative)?;
            builder::file_identity(&File::open(path)?)
        };
        let mut files = Vec::new();
        for held in &batch.files {
            files.push(FileRow {
                path: held.path.clone(),
                before: held.before.clone(),
                after: Some(held.after.clone()),
                identity: Some(identity(&held.path)?),
            });
        }
        let mut moves = Vec::new();
        for row in &batch.moves {
            // A file written before it moves is another file by then, holding the new bytes.
            let written = batch.files.iter().find(|held| held.path == row.from);
            let (content, identity) = match written {
                Some(held) => (Base::of(&held.after), None),
                None => {
                    let content = Base {
                        length: row.size,
                        hash: row.sum,
                    };
                    (content, Some(identity(&row.from)?))
                }
            };
            moves.push(MoveRow {
                row: row.clone(),
                content,
                identity,
            });
        }
        Ok(Intent { files, moves })
    }
}

/// Settle what an earlier change of `project` left, when it was cut. To be done off the UI thread
/// when the project is admitted. An absent record is clean; one that cannot be read is an error
/// and is kept.
pub fn recover_project(state: &Path, project: &Path) -> Result<Recovery, StoreError> {
    if !exists(&state.join(FOLDER))? {
        return Ok(Recovery::Clean);
    }
    Guard::take(state, project)?.settle()
}

/// Whether anything may write in `project`, or run or export it: an earlier change is settled
/// first, and when it cannot be, why.
pub fn settled(state: &Path, project: &Path) -> Result<(), String> {
    let found = recover_project(state, project).map_err(|error| refusal(state, error))?;
    found.blocks().map_or(Ok(()), Err)
}

/// What is to be done with `batch` in `project` is done whole, or is put back and said. A record
/// that stays after the change finished is not a failure: admission clears it.
pub fn apply(
    state: &Path,
    project: &Path,
    batch: &Batch,
    mut hook: impl FnMut(Step) -> io::Result<()>,
) -> Result<(), String> {
    let guard = Guard::writing(state, project)?;
    rows::preflight(project, batch)?;
    let intent = guard.prepare(batch).map_err(|error| error.to_string())?;
    let dir = guard.publish(&intent).map_err(|error| error.to_string())?;
    let rows = intent.files.len() + intent.moves.len();
    let mut done = 0;
    let mut failure = None;
    for index in 0..rows {
        let step = hook(Step::Before(index))
            .map_err(rows::Failed::before)
            .and_then(|()| rows::forward(project, &intent, index))
            .and_then(|()| hook(Step::After(index)).map_err(rows::Failed::after));
        match step {
            Ok(()) => done = index + 1,
            Err(failed) => {
                // A row that changed something may be half done: it is looked at with the rest.
                done = index + usize::from(failed.begun);
                failure = Some(failed.why);
                break;
            }
        }
    }
    let failure = failure.or_else(|| hook(Step::Commit).and_then(|()| record::commit(&dir)).err());
    let Some(why) = failure else {
        // A cleanup that fails is tried again at the next admission; the change is not repeated.
        drop(hook(Step::Cleanup).and_then(|()| guard.discard(&dir)));
        return Ok(());
    };
    let left = rows::put_back(project, &intent, done);
    Err(guard.reversed(&dir, why.to_string(), left))
}

#[cfg(test)]
mod tests;
