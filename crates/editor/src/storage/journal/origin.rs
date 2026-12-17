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

use crate::storage::disk::classify;
use crate::storage::{StoreError, nonce};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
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

/// The name of `journals`, if it has one. Nothing is created.
pub(super) fn known(journals: &Path) -> Option<String> {
    let text = fs::read_to_string(journals.join(FILE)).ok()?;
    let name = text.trim();
    valid(name).then(|| name.to_owned())
}

/// The name of `journals`, given to it now if it has none.
pub fn of(journals: &Path) -> Result<String, StoreError> {
    fs::create_dir_all(journals).map_err(|error| classify(&error))?;
    if let Some(name) = known(journals) {
        return Ok(name);
    }
    let name = fresh();
    let created = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(journals.join(FILE));
    match created {
        Ok(mut file) => {
            file.write_all(name.as_bytes())
                .map_err(|error| classify(&error))?;
            Ok(name)
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            // Another editor is writing it now, or someone left a file that is
            // not a name. Nothing is replaced either way.
            known(journals).ok_or(StoreError::Busy)
        }
        Err(error) => Err(classify(&error)),
    }
}
