//! Whether two paths name one file, including through hard links.

use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Alias {
    Same,
    Distinct,
    /// The files could not be told apart: they look alike and something else
    /// holds them open. Callers admitting a file must refuse, not assume.
    Unknown,
}

/// Compare two resolved paths. A missing file is only the same as an
/// identical path.
pub fn compare(first: &Path, second: &Path) -> Alias {
    if first == second {
        Alias::Same
    } else {
        probe::compare(first, second)
    }
}

#[cfg(windows)]
mod probe {
    use super::Alias;
    use std::fs::{self, File, OpenOptions};
    use std::io;
    use std::os::windows::fs::{MetadataExt as _, OpenOptionsExt as _};
    use std::path::Path;

    const SHARING_VIOLATION: i32 = 32;

    pub fn compare(first: &Path, second: &Path) -> Alias {
        // Reading attributes needs no share access, and every link to a file
        // reports the same ones.
        match (fs::metadata(first), fs::metadata(second)) {
            (Ok(one), Ok(other)) => {
                let alike = one.file_size() == other.file_size()
                    && one.creation_time() == other.creation_time()
                    && one.last_write_time() == other.last_write_time();
                if !alike {
                    return Alias::Distinct;
                }
            }
            (Err(error), _) | (_, Err(error)) => {
                return if error.kind() == io::ErrorKind::NotFound {
                    Alias::Distinct
                } else {
                    Alias::Unknown
                };
            }
        }
        match (exclusive(first, second), exclusive(second, first)) {
            (Alias::Unknown, reverse) => reverse,
            (verdict, _) => verdict,
        }
    }

    /// Hold `held` without sharing and see whether that shuts `other` out.
    fn exclusive(held: &Path, other: &Path) -> Alias {
        let Ok(guard) = OpenOptions::new().read(true).share_mode(0).open(held) else {
            return Alias::Unknown;
        };
        let blocked =
            File::open(other).is_err_and(|error| error.raw_os_error() == Some(SHARING_VIOLATION));
        drop(guard);
        match (blocked, File::open(other).is_ok()) {
            (false, _) => Alias::Distinct,
            (true, true) => Alias::Same,
            // Someone else took `other` between the two looks.
            (true, false) => Alias::Unknown,
        }
    }
}

#[cfg(not(windows))]
mod probe {
    use super::Alias;
    use std::fs;
    use std::io;
    use std::os::unix::fs::MetadataExt as _;
    use std::path::Path;

    pub fn compare(first: &Path, second: &Path) -> Alias {
        match (fs::metadata(first), fs::metadata(second)) {
            (Ok(one), Ok(other)) if one.dev() == other.dev() && one.ino() == other.ino() => {
                Alias::Same
            }
            (Ok(_), Ok(_)) => Alias::Distinct,
            (Err(error), _) | (_, Err(error)) if error.kind() == io::ErrorKind::NotFound => {
                Alias::Distinct
            }
            _ => Alias::Unknown,
        }
    }
}
