//! The personal list of recently used documents. It lives in the user's state
//! folder and only ever holds paths.

use super::{Disk, Expect, Fs as _, StoreError, disk, publish};
use std::path::{Path, PathBuf};

const HEADER: &str = "frameworks-recent 1";
const MAX_BYTES: usize = 512 * 1024;
pub const MAX_ENTRIES: usize = 12;

/// The stored list, newest first. A missing file is an empty list.
pub fn read(file: &Path) -> Result<Vec<PathBuf>, StoreError> {
    let bytes = match Disk.read(file, MAX_BYTES) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(disk::classify(&error)),
    };
    if bytes.len() > MAX_BYTES {
        return Err(StoreError::TooLarge);
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| StoreError::NotText)?;
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return Err(StoreError::NotText);
    }
    Ok(lines
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .take(MAX_ENTRIES)
        .collect())
}

pub fn write(file: &Path, paths: &[PathBuf]) -> Result<(), StoreError> {
    let mut text = String::from(HEADER);
    text.push('\n');
    for path in paths.iter().take(MAX_ENTRIES) {
        // A path that cannot be stored faithfully is left out of the list.
        match path.to_str() {
            Some(line) if !line.contains(['\n', '\r']) => {
                text.push_str(line);
                text.push('\n');
            }
            _ => {}
        }
    }
    let folder = file.parent().ok_or(StoreError::InvalidPath)?;
    super::draft::private_folder(folder).map_err(|error| disk::classify(&error))?;
    publish(&Disk, file, text.as_bytes(), Expect::Owned)
        .map(|_| ())
        .map_err(|failed| failed.error)
}
