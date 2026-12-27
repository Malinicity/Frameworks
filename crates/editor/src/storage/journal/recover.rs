//! Finishing what an earlier run left unfinished.
//!
//! A journal is read from disk, and its checksum only tells a whole record
//! from a torn one: it says nothing about who wrote it. So nothing is done
//! with a record until what it asks for is something this editor writes: a
//! document replaced by a document, or a scene or resource of the engine by
//! another, from the staging file of that file, next to it.

use super::{
    Claim, EXTENSION, Entry, MAX_JOURNAL_BYTES, MAX_JOURNALS, Parsed, Recovered, discard, origin,
    parse,
};
use crate::storage::disk::{Fs, classify, is_staging_of};
use crate::storage::swap::{Swapped, swap};
use crate::storage::{Base, StoreError};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use visual::document::{MAX_BYTES, decode};

enum State {
    Published,
    Pending,
    Conflicting,
    /// The record asks for a replacement this editor never performs.
    Foreign,
}

/// Whether `bytes` are what this editor writes to a file named like `path`: a
/// document, or a scene or resource of the engine.
fn is_ours(path: &Path, bytes: &[u8]) -> bool {
    let engine = path
        .extension()
        .is_some_and(|held| held == "tscn" || held == "tres");
    std::str::from_utf8(bytes).is_ok_and(|text| {
        if engine {
            builder::is_scene(text)
        } else {
            decode(text).is_ok()
        }
    })
}

/// Whether the paths of `entry` are ones a publication would have recorded.
fn names_a_publication(files: &impl Fs, entry: &Entry) -> Result<bool, StoreError> {
    Ok(files.resolve(&entry.path)? == entry.path && is_staging_of(&entry.staged, &entry.path))
}

/// The content at `path`, or `None` when there is none there.
fn found(files: &impl Fs, path: &Path) -> Result<Option<Vec<u8>>, StoreError> {
    match files.read(path, MAX_BYTES) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        // Not read is not different: it is read again later.
        Err(error) => Err(classify(&error)),
    }
}

fn state(files: &impl Fs, entry: &Entry) -> Result<State, StoreError> {
    let Some(bytes) = found(files, &entry.path)? else {
        return Ok(State::Conflicting);
    };
    let current = Base::of(&bytes);
    if current == entry.after {
        // Once exchanged, the staging name leads to what was replaced. Anything
        // else there was written by another program and is not to be removed.
        let displaced = found(files, &entry.staged)?;
        if displaced.is_some_and(|held| {
            let held = Base::of(&held);
            held != entry.before && held != entry.after
        }) {
            return Ok(State::Conflicting);
        }
        // Only what it writes is taken as published, so that what follows, the
        // removal of the staging file, rests on the same proof as a replacement.
        return Ok(if is_ours(&entry.path, &bytes) {
            State::Published
        } else {
            State::Foreign
        });
    }
    if current != entry.before {
        return Ok(State::Conflicting);
    }
    let Some(staged) = found(files, &entry.staged)? else {
        return Ok(State::Conflicting);
    };
    if Base::of(&staged) != entry.after {
        return Ok(State::Conflicting);
    }
    let ours = |bytes: &[u8]| is_ours(&entry.path, bytes);
    Ok(if ours(&bytes) && ours(&staged) {
        State::Pending
    } else {
        State::Foreign
    })
}

/// Leave the journal as it is for a later attempt.
fn wait(claim: Claim, path: PathBuf, error: StoreError) -> Recovered {
    claim.release();
    Recovered::Deferred { path, error }
}

fn set_aside(claim: Claim, journal: &Path, outcome: Recovered) -> Recovered {
    match claim.retire() {
        Ok(()) => outcome,
        Err(error) => Recovered::Deferred {
            path: journal.to_path_buf(),
            error,
        },
    }
}

fn finish_set(files: &impl Fs, claim: Claim, journal: &Path, entries: &[Entry]) -> Recovered {
    let deferred = |claim, entry: &Entry, error| wait(claim, entry.path.clone(), error);
    // Every record is admitted before anything is touched, staging files included.
    for entry in entries {
        match names_a_publication(files, entry) {
            Ok(true) => {}
            Ok(false) => return set_aside(claim, journal, Recovered::Foreign(journal.into())),
            Err(error) => return deferred(claim, entry, error),
        }
    }
    let mut pending = Vec::new();
    let mut published = Vec::new();
    for entry in entries {
        match state(files, entry) {
            Ok(State::Published) => published.push(entry),
            Ok(State::Pending) => pending.push(entry),
            Ok(State::Foreign) => {
                return set_aside(claim, journal, Recovered::Foreign(journal.into()));
            }
            Ok(State::Conflicting) => {
                let kept = entries.iter().map(|entry| entry.staged.clone());
                let kept = kept.filter(|staged| staged.exists()).collect();
                let path = entry.path.clone();
                return set_aside(claim, journal, Recovered::Conflicted { path, kept });
            }
            Err(error) => return deferred(claim, entry, error),
        }
    }
    for entry in published {
        discard(files, std::slice::from_ref(entry));
    }
    for entry in pending {
        match swap(files, &entry.staged, &entry.path, entry.before) {
            Swapped::Done => discard(files, std::slice::from_ref(entry)),
            Swapped::Refused(error) => return deferred(claim, entry, error),
            // The next recovery finds what another program wrote and keeps it.
            Swapped::Kept => return deferred(claim, entry, StoreError::Changed),
        }
    }
    claim.finish(files);
    Recovered::Completed(entries.iter().map(|entry| entry.path.clone()).collect())
}

fn one(files: &impl Fs, journals: &Path, journal: PathBuf) -> Option<Recovered> {
    let claim = match Claim::of(&journal) {
        Ok(Some(claim)) => claim,
        // Another editor is working on it, and will report it.
        Ok(None) => return None,
        Err(error) => {
            return Some(Recovered::Deferred {
                path: journal,
                error,
            });
        }
    };
    let bytes = match files.read(&journal, MAX_JOURNAL_BYTES) {
        Ok(bytes) => bytes,
        // Finished by another editor since it was listed.
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            claim.release();
            return None;
        }
        // Not read is not damaged.
        Err(error) => return Some(wait(claim, journal, classify(&error))),
    };
    Some(match parse(&bytes) {
        Some(parsed) if parsed.origin.is_some() => match origin::known(files, journals) {
            Ok(ours) if parsed.origin == ours => {
                finish_set(files, claim, &journal, &parsed.entries)
            }
            Ok(_) => ask(claim, journal, parsed, &bytes),
            Err(error) => wait(claim, journal, error),
        },
        Some(parsed) => ask(claim, journal, parsed, &bytes),
        None => set_aside(claim, &journal, Recovered::Unreadable(journal.clone())),
    })
}

/// Leave a record whole and unproven where it is, to be put to the user as
/// the `bytes` it was read from, whose identity is what an allowance must name.
fn ask(claim: Claim, journal: PathBuf, parsed: Parsed, bytes: &[u8]) -> Recovered {
    claim.release();
    Recovered::Unproven {
        journal,
        files: parsed.entries.into_iter().map(|entry| entry.path).collect(),
        seal: Base::of(bytes),
    }
}

/// Whether `journal` is a journal of the folder `journals`, and not a path
/// that merely ends the same way.
fn is_journal_of(journals: &Path, journal: &Path) -> bool {
    journal.parent() == Some(journals) && journal.extension().is_some_and(|ext| ext == EXTENSION)
}

/// Finish the set of a journal that was found not to carry the origin of its
/// folder, because the user allowed it. Everything else that recovery asks of
/// a record is asked here too: what is allowed is the authority of the record,
/// not its structure or the state of the files.
///
/// The allowance is for the bytes the user was shown, whose identity is
/// `seal`. The journal is read once, under its claim, and what is done is done
/// from those bytes. If they are not the ones that were shown, nothing is done
/// and the record is put to the user again as it is now.
pub fn adopt(files: &impl Fs, journals: &Path, journal: &Path, seal: Base) -> Recovered {
    let deferred = |error| Recovered::Deferred {
        path: journal.to_path_buf(),
        error,
    };
    if !is_journal_of(journals, journal) {
        return Recovered::Foreign(journal.to_path_buf());
    }
    if !journal.is_file() {
        return deferred(StoreError::NotFound);
    }
    let claim = match Claim::of(journal) {
        Ok(Some(claim)) => claim,
        Ok(None) => return deferred(StoreError::Busy),
        Err(error) => return deferred(error),
    };
    let bytes = match files.read(journal, MAX_JOURNAL_BYTES) {
        Ok(bytes) => bytes,
        Err(error) => return wait(claim, journal.to_path_buf(), classify(&error)),
    };
    match parse(&bytes) {
        Some(parsed) if Base::of(&bytes) == seal => {
            match finish_set(files, claim, journal, &parsed.entries) {
                Recovered::Completed(done) => Recovered::Adopted(done),
                other => other,
            }
        }
        Some(parsed) => ask(claim, journal.to_path_buf(), parsed, &bytes),
        None => set_aside(claim, journal, Recovered::Unreadable(journal.to_path_buf())),
    }
}

/// Set aside a journal that was found not to carry the origin of its folder,
/// because the user said so. Nothing it names is touched, and it is kept,
/// renamed, for anyone who wants to read it.
pub fn decline(journals: &Path, journal: &Path) -> Result<(), StoreError> {
    if !is_journal_of(journals, journal) {
        return Err(StoreError::InvalidPath);
    }
    if !journal.is_file() {
        return Err(StoreError::NotFound);
    }
    Claim::of(journal)?.ok_or(StoreError::Busy)?.retire()
}

/// The journals among `listing`, in a stable order, and the first entry the
/// operating system refused to describe.
fn journals_in(
    listing: impl Iterator<Item = io::Result<PathBuf>>,
) -> (Vec<PathBuf>, Option<StoreError>) {
    let mut found = Vec::new();
    let mut refused = None;
    for entry in listing {
        match entry {
            Ok(path) if path.extension().is_some_and(|value| value == EXTENSION) => {
                found.push(path);
            }
            Ok(_) => {}
            Err(error) => {
                refused.get_or_insert(classify(&error));
            }
        }
    }
    found.sort();
    (found, refused)
}

/// Whether `journals` holds a set that an earlier run left unfinished. Nothing
/// is claimed, read or changed. "None" is only said when every entry was seen.
pub fn pending(journals: &Path) -> Result<bool, StoreError> {
    let listing = match fs::read_dir(journals) {
        Ok(listing) => listing,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(classify(&error)),
    };
    let (found, refused) = journals_in(listing.map(|entry| entry.map(|entry| entry.path())));
    match refused {
        Some(error) if found.is_empty() => Err(error),
        Some(_) | None => Ok(!found.is_empty()),
    }
}

/// Finish, or report, every set that an earlier run left unfinished in
/// `journals`. A folder that does not exist has none; a folder, or an entry of
/// it, that cannot be read is reported, because it may hold one.
pub fn recover(files: &impl Fs, journals: &Path) -> Vec<Recovered> {
    let unlisted = |error| Recovered::Unlisted {
        folder: journals.to_path_buf(),
        error,
    };
    let listing = match fs::read_dir(journals) {
        Ok(listing) => listing,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => return Vec::from([unlisted(classify(&error))]),
    };
    let (found, refused) = journals_in(listing.map(|entry| entry.map(|entry| entry.path())));
    let left = found.len().saturating_sub(MAX_JOURNALS);
    let found = found.into_iter().take(MAX_JOURNALS);
    let mut outcomes: Vec<Recovered> = found
        .filter_map(|journal| one(files, journals, journal))
        .collect();
    outcomes.extend(refused.map(unlisted));
    if left > 0 {
        outcomes.push(Recovered::Remaining {
            folder: journals.to_path_buf(),
            count: left,
        });
    }
    outcomes
}

/// The journals whose every file is inside `root`, each with those files: what
/// a session on one project may look at. A torn journal names no project.
/// Nothing is claimed or changed.
pub fn within(
    files: &impl Fs,
    journals: &Path,
    root: &Path,
) -> Result<Vec<(PathBuf, Vec<PathBuf>)>, StoreError> {
    let listing = match fs::read_dir(journals) {
        Ok(listing) => listing,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(classify(&error)),
    };
    let (found, refused) = journals_in(listing.map(|entry| entry.map(|entry| entry.path())));
    if let Some(error) = refused {
        return Err(error);
    }
    let mut own = Vec::new();
    for journal in found {
        let bytes = match files.read(&journal, MAX_JOURNAL_BYTES) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(classify(&error)),
        };
        let Some(parsed) = parse(&bytes) else {
            continue;
        };
        let paths: Vec<PathBuf> = parsed.entries.into_iter().map(|held| held.path).collect();
        if !paths.is_empty() && paths.iter().all(|path| path.starts_with(root)) {
            own.push((journal, paths));
        }
    }
    Ok(own)
}

/// `recover`, of the journals `within` `root` alone.
pub fn recover_within(
    files: &impl Fs,
    journals: &Path,
    root: &Path,
) -> Result<Vec<Recovered>, StoreError> {
    let own = within(files, journals, root)?;
    let own = own.into_iter().take(MAX_JOURNALS);
    Ok(own
        .filter_map(|(journal, _)| one(files, journals, journal))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{StoreError, journals_in};
    use std::io;
    use std::path::PathBuf;

    #[test]
    fn an_entry_that_cannot_be_described_does_not_hide_the_others() {
        let listing = [
            Ok(PathBuf::from("2.fwjournal")),
            Err(io::Error::from(io::ErrorKind::PermissionDenied)),
            Ok(PathBuf::from("notes.txt")),
            Ok(PathBuf::from("1.fwjournal")),
        ];
        let (found, refused) = journals_in(listing.into_iter());
        assert_eq!(
            found,
            [PathBuf::from("1.fwjournal"), PathBuf::from("2.fwjournal")]
        );
        assert_eq!(refused, Some(StoreError::Denied));
    }
}
