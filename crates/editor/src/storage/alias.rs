//! Whether two paths name one file, including through hard links.

use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Alias {
    Same,
    Distinct,
    /// The files could not be looked at. Callers admitting a file must refuse,
    /// not assume.
    Unknown,
}

/// Compare two resolved paths. A missing file is only the same as an
/// identical path.
pub fn compare(first: &Path, second: &Path) -> Alias {
    if first == second {
        return Alias::Same;
    }
    match (fs::metadata(first), fs::metadata(second)) {
        (Ok(one), Ok(other)) if one.dev() == other.dev() && one.ino() == other.ino() => Alias::Same,
        (Ok(_), Ok(_)) => Alias::Distinct,
        (Err(error), _) | (_, Err(error)) if error.kind() == io::ErrorKind::NotFound => {
            Alias::Distinct
        }
        _ => Alias::Unknown,
    }
}
