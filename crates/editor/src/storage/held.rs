//! A lock file of the editor, held by one owner at a time. The owner that leaves
//! removes the file while it still holds it, so what was locked is checked to be
//! what is at the path.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

/// How often a lock file removed between its opening and its lock is opened again.
const ATTEMPTS: u8 = 8;

/// The lock file at `path`, made when it is not there.
pub(super) fn created(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
}

/// The file `open` gives at `path`, locked for as long as it lives; nothing while
/// another holds it.
pub(super) fn alone(
    path: &Path,
    open: impl Fn(&Path) -> io::Result<File>,
) -> io::Result<Option<File>> {
    for _ in 0..ATTEMPTS {
        let file = open(path)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(error),
        }
        if is_at(&file, path)? {
            return Ok(Some(file));
        }
    }
    Ok(None)
}

fn is_at(held: &File, path: &Path) -> io::Result<bool> {
    let held = builder::file_identity(held)?;
    match File::open(path) {
        Ok(there) => Ok(builder::file_identity(&there)? == held),
        // A file that is being removed refuses to be opened.
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
            ) =>
        {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::{alone, created};
    use crate::storage::tests::Scratch;
    use std::cell::Cell;
    use std::fs;

    #[test]
    fn a_lock_file_removed_before_it_was_locked_is_not_the_one_held()
    -> Result<(), Box<dyn std::error::Error>> {
        let scratch = Scratch::new()?;
        let path = scratch.file("owner.lock");
        let opened = Cell::new(0);
        let held = alone(&path, |path| {
            let file = created(path)?;
            if opened.replace(opened.get() + 1) == 0 {
                fs::remove_file(path)?;
            }
            Ok(file)
        })?;
        assert_eq!(opened.get(), 2);
        assert!(held.is_some());
        assert!(alone(&path, created)?.is_none(), "what is there is held");
        drop(held);
        assert!(alone(&path, created)?.is_some());
        Ok(())
    }
}
