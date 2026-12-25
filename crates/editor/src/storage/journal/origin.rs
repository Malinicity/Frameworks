//! Which folder a journal was written for.
//!
//! The record of a journal is checksummed, and that only tells a whole record
//! from a torn one. What a journal may ask for is limited by its structure,
//! and that only tells a save from something else. Neither says that this
//! editor installation wrote it. The folder of journals therefore holds one
//! random name of its own, created by the first save that needs it, and every
//! journal written for the folder repeats it. Recovery completes only a
//! journal that carries the name of the folder it is found in.
//!
//! This is provenance, not secrecy. A program running as the same user can
//! read the name, and it could as well write the documents directly, so the
//! name is no defense against it. It tells apart what this installation wrote
//! from what arrived from elsewhere: a journal copied from another profile or
//! machine, one restored without its folder, or one from a build that did not
//! name its folder.

use crate::storage::disk::{self, Failed, Fs, classify};
use crate::storage::{Base, Expect, StoreError, nonce};
use std::fs;
use std::io;
use std::path::Path;

const FILE: &str = "origin";
const MAX_LEN: usize = 64;

fn fresh() -> String {
    let mut name = nonce().to_string();
    name.push('-');
    name.push_str(&nonce().to_string());
    name
}

fn valid(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_LEN
        && name.bytes().all(|b| b.is_ascii_digit() || b == b'-')
}

/// What the file of the name holds, if there is one.
fn held(files: &impl Fs, journals: &Path) -> Result<Option<Vec<u8>>, StoreError> {
    match files.read(&journals.join(FILE), MAX_LEN) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(classify(&error)),
    }
}

fn named(bytes: &[u8]) -> Option<String> {
    let name = std::str::from_utf8(bytes).ok()?.trim();
    valid(name).then(|| name.to_owned())
}

/// The name of `journals`, if it has one. Nothing is created. A name that
/// cannot be read now is an error, not the absence of one.
pub(super) fn known(files: &impl Fs, journals: &Path) -> Result<Option<String>, StoreError> {
    Ok(held(files, journals)?.as_deref().and_then(named))
}

/// The name of `journals`, given to it now if it has none. It is published
/// whole, so a stopped write leaves no part of it.
pub fn of(files: &impl Fs, journals: &Path) -> Result<String, StoreError> {
    fs::create_dir_all(journals).map_err(|error| classify(&error))?;
    let found = held(files, journals)?;
    if let Some(name) = found.as_deref().and_then(named) {
        return Ok(name);
    }
    let expect = match found {
        None => Expect::Absent,
        // A file left without content by a stopped write names nothing.
        Some(bytes) if bytes.iter().all(|&byte| byte == 0) => Expect::Matches(Base::of(&bytes)),
        // Someone left a file that is not a name. It is not replaced.
        Some(_) => return Err(StoreError::Busy),
    };
    let file = files.resolve(&journals.join(FILE))?;
    match disk::publish(files, &file, fresh().as_bytes(), expect) {
        // Published by this editor, or by another one first: what is there counts.
        Ok(_)
        | Err(Failed {
            error: StoreError::Exists | StoreError::Changed,
            ..
        }) => known(files, journals)?.ok_or(StoreError::Busy),
        Err(failed) => Err(failed.error),
    }
}
