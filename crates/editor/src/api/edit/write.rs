//! Putting an edited document in its file with the writer the editor saves
//! with: staged beside it, verified, and put there only over the expected
//! content.

use super::super::contract::{Code, DocumentStamp, Refusal, text};
use crate::storage::{self, Disk, Expect, StoreError, Warning};
use builder::Json;
use std::path::Path;

pub(super) fn failed(path: &str, error: StoreError) -> Refusal {
    let code = match error {
        StoreError::Changed => Code::StaleRevision,
        StoreError::Exists => Code::AlreadyExists,
        StoreError::NotFound => Code::NotFound,
        StoreError::OlderFormat => Code::ConfirmationRequired,
        _ => Code::WriteFailed,
    };
    let message = [path, ": ", &error.said()].concat();
    Refusal::new(code, message)
}

/// A file is only moved to a newer format when the request says it may, and a
/// copy of it is then kept beside it.
pub(super) fn admit_format(
    path: &Path,
    stamp: &DocumentStamp,
    schema: u32,
    upgrade: bool,
) -> Result<(), Refusal> {
    storage::admit_format(&Disk, path, stamp.revision.0, schema, upgrade).map_err(|error| {
        let mut refused = failed(&stamp.path, error);
        if error == StoreError::OlderFormat {
            refused.message.push_str(" \"upgrade\": true accepts it");
        }
        refused
    })
}

/// Whether writing `schema` over the file has to be accepted first. Looking
/// changes nothing.
pub(super) fn needs_upgrade(path: &Path, stamp: &DocumentStamp, schema: u32) -> bool {
    let asked = storage::admit_format(&Disk, path, stamp.revision.0, schema, false);
    asked == Err(StoreError::OlderFormat)
}

/// Write `bytes`, and say what could not be done after they were.
pub(super) fn publish(
    path: &Path,
    named: &str,
    bytes: &[u8],
    expect: Expect,
) -> Result<Option<(String, Json)>, Refusal> {
    let published = storage::publish(&Disk, path, bytes, expect)
        .map_err(|refused| failed(named, refused.error))?;
    let warning = published.warning.map(Warning::message);
    Ok(warning.map(|held| (String::from("warning"), text(held))))
}
