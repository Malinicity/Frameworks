//! One folder as the chooser shows it.

use super::{Entry, Purpose};
use crate::storage::StoreError;
use std::path::Path;

/// Entries shown for one folder. A file beyond them opens by typing its name.
const MAX_ENTRIES: usize = 2_000;

/// What was listed, with what had to be left out.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub(super) entries: Vec<Entry>,
    /// Folders and documents beyond the display limit.
    pub(super) more: usize,
    /// Entries the operating system refused to describe.
    pub(super) unreadable: usize,
}

pub(super) fn list(folder: &Path, purpose: Purpose) -> Result<Listing, StoreError> {
    let read = std::fs::read_dir(folder).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => StoreError::NotFound,
        std::io::ErrorKind::PermissionDenied => StoreError::Denied,
        _ => StoreError::Io,
    })?;
    let mut listing = Listing::default();
    for item in read {
        let Ok(item) = item else {
            listing.unreadable += 1;
            continue;
        };
        let path = item.path();
        let is_folder = path.is_dir();
        let name = item.file_name().to_string_lossy().into_owned();
        if (is_folder && !name.starts_with('.')) || (!is_folder && purpose.takes(&path)) {
            listing.entries.push(Entry {
                folder: is_folder,
                name,
            });
        }
    }
    // Sorted before it is bounded, so what is shown does not depend on the
    // order in which the filesystem enumerates.
    listing
        .entries
        .sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| a.name.cmp(&b.name)));
    listing.more = listing.entries.len().saturating_sub(MAX_ENTRIES);
    listing.entries.truncate(MAX_ENTRIES);
    Ok(listing)
}
