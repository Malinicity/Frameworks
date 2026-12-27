//! Publishing several documents as one operation.
//!
//! A filesystem replaces one file at a time, so a set is made recoverable
//! instead of atomic. Every new content is staged and verified, and every
//! destination is held and compared with what the editor last saw, before
//! anything is replaced. The intent is then written down, with what each
//! destination held and what it is to hold. From that moment a stop at any
//! point leaves a journal from which the set is finished, or from which a
//! later change by someone else is recognized and left alone.

mod origin;
mod recover;

pub(crate) use origin::of as origin;
pub use recover::pending;
pub use recover::{adopt, decline, recover, recover_within, within};

use super::disk::{self, Fs, classify, staging_path};
use super::held::{self, Held};
use super::swap::{Swapped, look, swap};
use super::{Base, Expect, StoreError, nonce};
use std::fs;
use std::path::{Path, PathBuf};
const HEADER: &str = "frameworks-journal 2";
/// Journals written before they named the folder they belong to.
const ANONYMOUS_HEADER: &str = "frameworks-journal 1";
const ORIGIN: &str = "origin ";
const CHECKSUM: &str = "checksum ";
const EXTENSION: &str = "fwjournal";
const LOCK_EXTENSION: &str = "lock";
/// A journal that was reported and will not be acted on again.
const RETIRED_EXTENSION: &str = "reported";
/// Documents one set may hold, and journals one scan looks at.
const MAX_ENTRIES: usize = 1024;
/// How many journals one start looks at.
const MAX_JOURNALS: usize = 64;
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
    /// The same, because the user allowed a record this editor could not prove
    /// it had written. Recovery on its own never reports this.
    Adopted(Vec<PathBuf>),
    /// Someone changed `path` since the set was started, so nothing more was
    /// replaced. `kept` are the files holding the content that was not published.
    Conflicted { path: PathBuf, kept: Vec<PathBuf> },
    /// The set could not be finished now. The journal stays for a later attempt.
    Deferred { path: PathBuf, error: StoreError },
    /// The journal itself could not be understood. Nothing was replaced.
    Unreadable(PathBuf),
    /// The journal asks for a replacement this editor never performs: of a
    /// file that is not a document, or from a file that is not the staging
    /// file of its document. Nothing was replaced.
    Foreign(PathBuf),
    /// The journal is whole, but this editor installation did not write it:
    /// it does not carry the origin of the folder it was found in. Nothing was
    /// replaced and the files it names were not touched. It stays where it is,
    /// to be adopted or set aside by the user; `files` are what it would replace
    /// and `seal` is the identity of the bytes they were read from, which an
    /// adoption must present.
    Unproven {
        journal: PathBuf,
        files: Vec<PathBuf>,
        seal: Base,
    },
    /// The folder of journals, or an entry of it, could not be read, so there
    /// may be saves that were not looked at.
    Unlisted { folder: PathBuf, error: StoreError },
    /// More journals were found than one scan looks at. They stay for the next.
    Remaining { folder: PathBuf, count: usize },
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

/// A journal on disk, locked for as long as this value lives.
pub(super) struct Claim {
    journal: PathBuf,
    lock: PathBuf,
    _held: Held,
}

impl Claim {
    /// `Ok(None)` while another editor works on the same journal.
    pub(super) fn of(journal: &Path) -> Result<Option<Self>, StoreError> {
        let lock = journal.with_extension(LOCK_EXTENSION);
        let held = Held::alone(&lock, held::created).map_err(|error| classify(&error))?;
        Ok(held.map(|held| Self {
            journal: journal.to_path_buf(),
            lock,
            _held: held,
        }))
    }

    fn finish(self, files: &impl Fs) {
        match files.remove(&self.journal) {
            // A journal that stays is found complete by the next recovery.
            Ok(()) | Err(_) => {}
        }
        self.release();
    }

    /// Let go of the journal, leaving it as it is, to be claimed again.
    fn release(self) {
        // The file goes while it is held, so nobody locks one that is leaving.
        match fs::remove_file(&self.lock) {
            Ok(()) | Err(_) => {}
        }
        drop(self._held);
    }

    fn retire(self) -> Result<(), StoreError> {
        let retired = self.journal.with_extension(RETIRED_EXTENSION);
        let renamed = fs::rename(&self.journal, retired).map_err(|error| classify(&error));
        self.release();
        renamed
    }
}

fn written(origin: &str, entries: &[Entry]) -> Result<String, StoreError> {
    let mut text = String::from(HEADER);
    text.push('\n');
    text.push_str(ORIGIN);
    text.push_str(origin);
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

/// What a journal says: the folder it was written for, if it says, and the
/// documents of its set.
struct Parsed {
    origin: Option<String>,
    entries: Vec<Entry>,
}

fn parse(bytes: &[u8]) -> Option<Parsed> {
    let text = std::str::from_utf8(bytes).ok()?;
    let split = text.rfind(CHECKSUM)?;
    let (body, tail) = text.split_at_checked(split)?;
    let checksum: u64 = tail.strip_prefix(CHECKSUM)?.parse().ok()?;
    if Base::of(body.as_bytes()).hash != checksum {
        return None;
    }
    let mut lines = body.lines();
    let origin = match lines.next()? {
        HEADER => Some(lines.next()?.strip_prefix(ORIGIN)?.to_owned()),
        ANONYMOUS_HEADER => None,
        _ => return None,
    };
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
    Some(Parsed { origin, entries })
}

/// Record `entries` as a new, locked journal in `journals`.
fn record(files: &impl Fs, journals: &Path, entries: &[Entry]) -> Result<Claim, StoreError> {
    let text = written(&origin::of(files, journals)?, entries)?;
    let mut name = nonce().to_string();
    name.push('.');
    name.push_str(EXTENSION);
    // A publication takes the path as the filesystem resolves it.
    let journal = files.resolve(&journals.join(name))?;
    let claim = Claim::of(&journal)?.ok_or(StoreError::Busy)?;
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
    // Every destination is looked at before the first one changes, and each
    // again as it changes.
    for (change, entry) in changes.iter().zip(&entries) {
        if let Err(error) = look(files, &entry.path, entry.before) {
            discard(files, &entries);
            return refused(change, error);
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
        let error = match swap(files, &entry.staged, &entry.path, entry.before) {
            Swapped::Done => {
                // The staging name leads to what was replaced, which is spent.
                discard(files, std::slice::from_ref(entry));
                published.push(entry.after);
                continue;
            }
            Swapped::Refused(error) => error,
            // What another program wrote stays under the staging name, and the
            // journal tells recovery to keep it.
            Swapped::Kept => {
                published.push(entry.after);
                StoreError::Changed
            }
        };
        let path = entry.path.clone();
        return if published.is_empty() {
            claim.finish(files);
            discard(files, &entries);
            SetResult::Refused { path, error }
        } else {
            // The journal stays for recovery to claim.
            claim.release();
            SetResult::Incomplete {
                published,
                path,
                error,
            }
        };
    }
    claim.finish(files);
    SetResult::Committed(published)
}
