//! Replacing a file where no program can be stopped from writing it: the two
//! names are exchanged in one step, and what was displaced is looked at.

use super::disk::{Fs, classify};
use super::{Base, StoreError};
use rustix::fs::{CWD, RenameFlags, renameat_with};
use rustix::io::Errno;
use std::fs;
use std::io;
use std::path::Path;
use visual::document::MAX_BYTES;

/// Swap the files that two names lead to, in one step.
pub fn exchange(one: &Path, other: &Path) -> io::Result<()> {
    renameat_with(CWD, one, CWD, other, RenameFlags::EXCHANGE).map_err(io::Error::from)
}

/// Whether `destination` may be replaced now: it is there, it may be written
/// and it holds `expected`. A rename asks none of that of a file.
pub(super) fn look(files: &impl Fs, destination: &Path, expected: Base) -> Result<(), StoreError> {
    let gone = |error: io::Error| match error.kind() {
        io::ErrorKind::NotFound => StoreError::Changed,
        _ => classify(&error),
    };
    if fs::metadata(destination)
        .map_err(gone)?
        .permissions()
        .readonly()
    {
        return Err(StoreError::Denied);
    }
    let current = files.read(destination, MAX_BYTES).map_err(gone)?;
    if Base::of(&current) == expected {
        Ok(())
    } else {
        Err(StoreError::Changed)
    }
}

/// How an exchange of a staged file for a destination ended.
pub(super) enum Swapped {
    /// `destination` holds the new content and `staged` the content expected.
    Done,
    /// Nothing changed.
    Refused(StoreError),
    /// `destination` holds the new content and `staged` what another program
    /// wrote meanwhile, which could not be put back.
    Kept,
}

/// Put the content of `staged` at `destination` if that still holds `expected`.
/// A write made between the look and the exchange leaves with what was
/// displaced, is seen there and is put back.
pub(super) fn swap(files: &impl Fs, staged: &Path, destination: &Path, expected: Base) -> Swapped {
    if let Err(error) = look(files, destination, expected) {
        return Swapped::Refused(error);
    }
    // The new file takes the permissions of the one it replaces.
    let exchanged = fs::metadata(destination)
        .and_then(|found| fs::set_permissions(staged, found.permissions()))
        .and_then(|()| files.exchange(staged, destination));
    if let Err(error) = exchanged {
        return Swapped::Refused(match error.kind() {
            io::ErrorKind::NotFound => StoreError::Changed,
            _ => classify_exchange(&error),
        });
    }
    let displaced = files.read(staged, MAX_BYTES);
    if displaced.is_ok_and(|bytes| Base::of(&bytes) == expected) {
        return Swapped::Done;
    }
    match files.exchange(staged, destination) {
        Ok(()) => Swapped::Refused(StoreError::Changed),
        Err(_) => Swapped::Kept,
    }
}

/// A file system that cannot exchange two names says the request is not one it
/// knows.
fn classify_exchange(error: &io::Error) -> StoreError {
    let unknown = [Errno::INVAL, Errno::NOSYS, Errno::OPNOTSUPP];
    if error.kind() == io::ErrorKind::Unsupported
        || Errno::from_io_error(error).is_some_and(|held| unknown.contains(&held))
    {
        StoreError::Unsupported
    } else {
        classify(error)
    }
}
