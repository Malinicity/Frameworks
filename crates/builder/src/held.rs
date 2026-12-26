//! Holds by the file locks of the system. They are advisory: they bind the
//! processes of Frameworks, which all take them. What another writer does is
//! looked for where it matters, not prevented.

use crate::paths;
use std::fs::{File, TryLockError};
use std::io;
use std::path::Path;
use std::time::Duration;

/// How long a refused lock is asked for again, in milliseconds. A process being
/// started holds for a moment the locks of every thread of this one, so a lock
/// that was just released can still be told as taken.
const WAITS: [u64; 4] = [1, 4, 16, 64];

fn granted(lock: impl Fn() -> Result<(), TryLockError>) -> io::Result<bool> {
    let mut asked = lock();
    for wait in WAITS {
        if !matches!(asked, Err(TryLockError::WouldBlock)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(wait));
        asked = lock();
    }
    match asked {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

/// Take `file` for this holder alone, until it is closed; false while another
/// holds it.
pub(crate) fn alone(file: &File) -> io::Result<bool> {
    granted(|| file.try_lock())
}

/// Open the file at `path` so that no process of Frameworks removes it while
/// what is returned stays open. One that is being removed is not found.
pub(crate) fn keep(path: &Path) -> io::Result<File> {
    let open = File::open(path).map_err(|error| paths::told(error, "hold", &[path]))?;
    // It may have been removed between the opening and the lock.
    if !granted(|| open.try_lock_shared())? || !paths::names(path, &open)? {
        let why = ["being removed: ", &path.to_string_lossy()].concat();
        return Err(io::Error::new(io::ErrorKind::NotFound, why));
    }
    Ok(open)
}

/// The file at `path`, taken to be removed with what goes with it; nothing
/// while somebody keeps it.
pub(crate) fn claim(path: &Path) -> io::Result<Option<File>> {
    let open = File::open(path)?;
    Ok(alone(&open)?.then_some(open))
}

#[cfg(test)]
mod tests {
    use super::{alone, claim, keep};
    use std::fs::{self, File};
    use std::io;

    #[test]
    fn what_is_kept_is_not_claimed_and_what_is_claimed_is_not_kept() -> io::Result<()> {
        let name = ["frameworks-held-", &std::process::id().to_string()].concat();
        let file = std::env::temp_dir().join(name);
        fs::write(&file, "library")?;
        let first = keep(&file)?;
        let second = keep(&file)?;
        assert!(claim(&file)?.is_none());
        drop(first);
        assert!(claim(&file)?.is_none(), "one of two still keeps it");
        drop(second);
        let claimed = claim(&file)?;
        assert!(claimed.is_some());
        assert!(!alone(&File::open(&file)?)?);
        let refused = keep(&file);
        assert!(refused.is_err_and(|error| error.kind() == io::ErrorKind::NotFound));
        drop(claimed);
        keep(&file)?;
        fs::remove_file(&file)?;
        assert!(keep(&file).is_err());
        Ok(())
    }
}
