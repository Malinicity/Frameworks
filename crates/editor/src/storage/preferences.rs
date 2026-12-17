//! Personal interface preferences, kept in the user's state folder and never
//! in documents.

use super::{Disk, Expect, Fs as _, StoreError, disk, publish};
use crate::theme::Contrast;
use std::path::Path;

const STANDARD: &str = "frameworks-preferences 1\ncontrast standard\n";
const HIGH: &str = "frameworks-preferences 1\ncontrast high\n";
const MAX_BYTES: usize = 256;

/// The stored choice. Anything missing or unreadable is the approved default.
pub fn read(file: &Path) -> Contrast {
    match Disk.read(file, MAX_BYTES) {
        Ok(bytes) if bytes == HIGH.as_bytes() => Contrast::High,
        Ok(_) | Err(_) => Contrast::Standard,
    }
}

pub fn write(file: &Path, contrast: Contrast) -> Result<(), StoreError> {
    let text = match contrast {
        Contrast::Standard => STANDARD,
        Contrast::High => HIGH,
    };
    let folder = file.parent().ok_or(StoreError::InvalidPath)?;
    std::fs::create_dir_all(folder).map_err(|error| disk::classify(&error))?;
    publish(&Disk, file, text.as_bytes(), Expect::Owned)
        .map(|_| ())
        .map_err(|failed| failed.error)
}
