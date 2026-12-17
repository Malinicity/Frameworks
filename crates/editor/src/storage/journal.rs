//! Publishing several documents as one operation.
//!
//! A filesystem replaces one file at a time, so a set is made recoverable
//! instead of atomic. Every new content is staged and verified, and every
//! destination is held and compared with what the editor last saw, before
//! anything is replaced. The intent is then written down, with what each
//! destination held and what it is to hold. From that moment a stop at any
//! point leaves a journal from which the set is finished, or from which a
//! later change by someone else is recognized and left alone.

use super::disk::{self, Fs, Held, classify, staging_path};
use super::{Base, Disk, Expect, StoreError, nonce};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use visual::document::MAX_BYTES;

const HEADER: &str = "frameworks-journal 1";
const CHECKSUM: &str = "checksum ";
const EXTENSION: &str = "fwjournal";
const LOCK_EXTENSION: &str = "lock";
/// A journal that was reported and will not be acted on again.
const RETIRED_EXTENSION: &str = "reported";
/// Documents one set may hold, and journals one scan looks at.
const MAX_ENTRIES: usize = 64;
/// A journal holds two paths and four numbers per document.
const MAX_JOURNAL_BYTES: usize = MAX_ENTRIES * 160 * 1024;

/// One document of a set.
pub struct Change {
    /// The resolved path of the file to replace.
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    /// What the file must still hold.
    pub expect: Base,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SetResult {
    /// Every document holds its new content, in the order they were given.
    Committed(Vec<Base>),
    /// No document was changed. `path` is the one that could not take part.
    Refused { path: PathBuf, error: StoreError },
    /// The first `published` documents hold their new content and the rest
    /// still hold the old. The journal stays for recovery to finish the set.
    Incomplete {
        published: Vec<Base>,
        path: PathBuf,
        error: StoreError,
    },
}

/// What recovery did about one journal.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Recovered {
    /// Every document of the set now holds its new content.
    Completed(Vec<PathBuf>),
    /// Someone changed `path` since the set was started, so nothing more was
    /// replaced. `kept` are the files holding the content that was not published.
    Conflicted { path: PathBuf, kept: Vec<PathBuf> },
    /// The set could not be finished now. The journal stays for a later attempt.
    Deferred { path: PathBuf, error: StoreError },
    /// The journal itself could not be understood. Nothing was replaced.
    Unreadable(PathBuf),
}

struct Entry {
    path: PathBuf,
    staged: PathBuf,
    before: Base,
    after: Base,
}

fn discard(files: &impl Fs, entries: &[Entry]) {
    for entry in entries {
        match files.remove(&entry.staged) {
            Ok(()) => {}
            // The staging name is private and random; a leftover harms nothing.
            Err(_leftover) => {}
        }
    }
}

/// Stage and verify the new content of one document.
fn stage(files: &impl Fs, change: &Change) -> Result<Entry, StoreError> {
    if files.resolve(&change.path)? != change.path {
        return Err(StoreError::Moved);
    }
    let staged = staging_path(&change.path)?;
    files.create(&staged).map_err(|error| classify(&error))?;
    let entry = Entry {
        path: change.path.clone(),
        staged,
        before: change.expect,
        after: Base::of(&change.bytes),
    };
    let verified = files
        .fill(&entry.staged, &change.bytes)
        .and_then(|()| files.read(&entry.staged, change.bytes.len()))
        .map_err(|error| classify(&error))
        .and_then(|written| {
            if written == change.bytes {
                Ok(())
            } else {
                Err(StoreError::Unverified)
            }
        });
    match verified {
        Ok(()) => Ok(entry),
        Err(error) => {
            discard(files, std::slice::from_ref(&entry));
            Err(error)
        }
    }
}

fn hold(files: &impl Fs, path: &Path, expected: Base) -> Result<Held, StoreError> {
    let held = match files.hold(path) {
        Ok(held) => held,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(StoreError::Changed);
        }
        Err(error) => return Err(classify(&error)),
    };
    if Base::of(&held.bytes) == expected {
        Ok(held)
    } else {
        Err(StoreError::Changed)
    }
}

/// A journal on disk, locked for as long as this value lives.
struct Claim {
    journal: PathBuf,
    lock: PathBuf,
    _held: File,
}

impl Claim {
    /// `Ok(None)` while another editor works on the same journal.
    fn of(journal: &Path) -> Result<Option<Self>, StoreError> {
        let lock = journal.with_extension(LOCK_EXTENSION);
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock)
            .map_err(|error| classify(&error))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self {
                journal: journal.to_path_buf(),
                lock,
                _held: file,
            })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(classify(&error)),
        }
    }

    fn finish(self, files: &impl Fs) {
        match files.remove(&self.journal) {
            // A journal that stays is found complete by the next recovery.
            Ok(()) | Err(_) => {}
        }
        drop(self._held);
        match fs::remove_file(&self.lock) {
            Ok(()) | Err(_) => {}
        }
    }

    fn retire(self) -> Result<(), StoreError> {
        let retired = self.journal.with_extension(RETIRED_EXTENSION);
        fs::rename(&self.journal, retired).map_err(|error| classify(&error))?;
        drop(self._held);
        match fs::remove_file(&self.lock) {
            Ok(()) | Err(_) => Ok(()),
        }
    }
}

fn written(entries: &[Entry]) -> Result<String, StoreError> {
    let mut text = String::from(HEADER);
    for entry in entries {
        for path in [&entry.path, &entry.staged] {
            let path = path.to_str().ok_or(StoreError::InvalidPath)?;
            if path.contains(['\n', '\r']) {
                return Err(StoreError::InvalidPath);
            }
            text.push('\n');
            text.push_str(path);
        }
        let numbers = [
            entry.before.length,
            entry.before.hash,
            entry.after.length,
            entry.after.hash,
        ];
        for value in numbers {
            text.push('\n');
            text.push_str(&value.to_string());
        }
    }
    text.push('\n');
    let checksum = Base::of(text.as_bytes()).hash;
    text.push_str(CHECKSUM);
    text.push_str(&checksum.to_string());
    Ok(text)
}

fn parse(bytes: &[u8]) -> Option<Vec<Entry>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let split = text.rfind(CHECKSUM)?;
    let (body, tail) = text.split_at_checked(split)?;
    let checksum: u64 = tail.strip_prefix(CHECKSUM)?.parse().ok()?;
    if Base::of(body.as_bytes()).hash != checksum {
        return None;
    }
    let mut lines = body.lines();
    if lines.next()? != HEADER {
        return None;
    }
    let mut entries = Vec::new();
    while let Some(path) = lines.next() {
        if entries.len() == MAX_ENTRIES {
            return None;
        }
        let staged = PathBuf::from(lines.next()?);
        let mut number = || lines.next()?.parse::<u64>().ok();
        let before = Base {
            length: number()?,
            hash: number()?,
        };
        let after = Base {
            length: number()?,
            hash: number()?,
        };
        entries.push(Entry {
            path: PathBuf::from(path),
            staged,
            before,
            after,
        });
    }
    Some(entries)
}

/// Record `entries` as a new, locked journal in `journals`.
fn record(files: &impl Fs, journals: &Path, entries: &[Entry]) -> Result<Claim, StoreError> {
    fs::create_dir_all(journals).map_err(|error| classify(&error))?;
    let mut name = nonce().to_string();
    name.push('.');
    name.push_str(EXTENSION);
    let journal = journals.join(name);
    let claim = Claim::of(&journal)?.ok_or(StoreError::Busy)?;
    let text = written(entries)?;
    match disk::publish(files, &journal, text.as_bytes(), Expect::Absent) {
        Ok(_) => Ok(claim),
        Err(failed) => {
            claim.finish(files);
            Err(failed.error)
        }
    }
}

/// Replace every document of `changes`, or none, or — if the filesystem fails
/// part way — a first part of them with a journal left to finish the rest.
pub fn publish(files: &impl Fs, journals: &Path, changes: &[Change]) -> SetResult {
    let refused = |change: &Change, error| SetResult::Refused {
        path: change.path.clone(),
        error,
    };
    let mut entries = Vec::new();
    for change in changes.iter().take(MAX_ENTRIES) {
        match stage(files, change) {
            Ok(entry) => entries.push(entry),
            Err(error) => {
                discard(files, &entries);
                return refused(change, error);
            }
        }
    }
    let Some(first) = changes.first() else {
        return SetResult::Committed(Vec::new());
    };
    if let Some(excess) = changes.get(MAX_ENTRIES) {
        discard(files, &entries);
        return refused(excess, StoreError::TooLarge);
    }
    // Every destination is held before the first one changes, and until the
    // last one has.
    let mut held = Vec::new();
    for (change, entry) in changes.iter().zip(&entries) {
        match hold(files, &entry.path, entry.before) {
            Ok(guard) => held.push(guard),
            Err(error) => {
                discard(files, &entries);
                return refused(change, error);
            }
        }
    }
    let claim = match record(files, journals, &entries) {
        Ok(claim) => claim,
        Err(error) => {
            discard(files, &entries);
            return refused(first, error);
        }
    };
    let mut published = Vec::new();
    for entry in &entries {
        if let Err(error) = files.replace(&entry.staged, &entry.path) {
            if published.is_empty() {
                claim.finish(files);
                discard(files, &entries);
            }
            let path = entry.path.clone();
            let error = classify(&error);
            return if published.is_empty() {
                SetResult::Refused { path, error }
            } else {
                SetResult::Incomplete {
                    published,
                    path,
                    error,
                }
            };
        }
        published.push(entry.after);
    }
    drop(held);
    claim.finish(files);
    SetResult::Committed(published)
}

enum State {
    Published,
    Pending(Held),
    Conflicting,
}

fn state(files: &impl Fs, entry: &Entry) -> Result<State, StoreError> {
    let held = match files.hold(&entry.path) {
        Ok(held) => held,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(State::Conflicting);
        }
        Err(error) => return Err(classify(&error)),
    };
    let current = Base::of(&held.bytes);
    if current == entry.after {
        return Ok(State::Published);
    }
    let staged = files.read(&entry.staged, MAX_BYTES);
    let intact = staged.is_ok_and(|bytes| Base::of(&bytes) == entry.after);
    Ok(if current == entry.before && intact {
        State::Pending(held)
    } else {
        State::Conflicting
    })
}

fn finish_set(files: &impl Fs, claim: Claim, entries: &[Entry]) -> Recovered {
    let deferred = |entry: &Entry, error| Recovered::Deferred {
        path: entry.path.clone(),
        error,
    };
    let mut pending = Vec::new();
    for entry in entries {
        match state(files, entry) {
            Ok(State::Published) => discard(files, std::slice::from_ref(entry)),
            Ok(State::Pending(held)) => pending.push((entry, held)),
            Ok(State::Conflicting) => {
                let kept = entries.iter().map(|entry| entry.staged.clone());
                let kept = kept.filter(|staged| staged.exists()).collect();
                let path = entry.path.clone();
                return match claim.retire() {
                    Ok(()) => Recovered::Conflicted { path, kept },
                    Err(error) => deferred(entry, error),
                };
            }
            Err(error) => return deferred(entry, error),
        }
    }
    for (entry, held) in &pending {
        if let Err(error) = files.replace(&entry.staged, &entry.path) {
            return deferred(entry, classify(&error));
        }
        debug_assert_eq!(Base::of(&held.bytes), entry.before);
    }
    claim.finish(files);
    Recovered::Completed(entries.iter().map(|entry| entry.path.clone()).collect())
}

/// Finish, or report, every set that an earlier run left unfinished in `journals`.
pub fn recover(files: &impl Fs, journals: &Path) -> Vec<Recovered> {
    let Ok(listing) = fs::read_dir(journals) else {
        return Vec::new();
    };
    let found = listing.filter_map(|entry| Some(entry.ok()?.path()));
    let found = found.filter(|path| path.extension().is_some_and(|value| value == EXTENSION));
    let mut outcomes = Vec::new();
    for journal in found.take(MAX_ENTRIES) {
        let claim = match Claim::of(&journal) {
            Ok(Some(claim)) => claim,
            Ok(None) => continue,
            Err(error) => {
                outcomes.push(Recovered::Deferred {
                    path: journal,
                    error,
                });
                continue;
            }
        };
        let bytes = Disk.read(&journal, MAX_JOURNAL_BYTES);
        let outcome = match bytes.ok().as_deref().and_then(parse) {
            Some(entries) => finish_set(files, claim, &entries),
            None => match claim.retire() {
                Ok(()) => Recovered::Unreadable(journal),
                Err(error) => Recovered::Deferred {
                    path: journal,
                    error,
                },
            },
        };
        outcomes.push(outcome);
    }
    outcomes
}
