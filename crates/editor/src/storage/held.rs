//! A lock on a file of the editor, held by one owner at a time. A process being
//! started has for a moment a copy of every open file of this one, so a lock is
//! let go of by name and not by closing the file. A lock file may be removed by
//! the owner that leaves, so what was locked is checked to be what is there.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;

/// How often a lock file removed between its opening and its lock is opened again.
const ATTEMPTS: u8 = 8;

/// The exclusive lock of a file, for as long as this lives.
pub(super) struct Held(File);

/// The lock file at `path`, made when it is not there.
pub(super) fn created(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
}

impl Held {
    /// The lock of the file `open` gives at `path`; nothing while another holds it.
    pub(super) fn alone(
        path: &Path,
        open: impl Fn(&Path) -> io::Result<File>,
    ) -> io::Result<Option<Self>> {
        for _ in 0..ATTEMPTS {
            let file = open(path)?;
            match file.try_lock() {
                Ok(()) => {}
                Err(TryLockError::WouldBlock) => return Ok(None),
                Err(TryLockError::Error(error)) => return Err(error),
            }
            let held = Self(file);
            if held.is_at(path)? {
                return Ok(Some(held));
            }
        }
        Ok(None)
    }

    fn is_at(&self, path: &Path) -> io::Result<bool> {
        let held = self.0.metadata()?;
        match fs::metadata(path) {
            Ok(there) => Ok(there.dev() == held.dev() && there.ino() == held.ino()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // What cannot be let go of by name goes when the file is closed.
        match self.0.unlock() {
            Ok(()) | Err(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Held, created};
    use std::cell::Cell;
    use std::fs;
    use std::io;
    use std::path::PathBuf;

    fn place(name: &str) -> PathBuf {
        std::env::temp_dir().join([name, &std::process::id().to_string()].concat())
    }

    #[test]
    fn a_lock_let_go_of_is_free_while_a_copy_of_its_file_stays_open() -> io::Result<()> {
        let path = place("frameworks-held-copy-");
        let held = Held::alone(&path, created)?;
        // As a process being started has it, before it becomes its program.
        let copy = held.as_ref().map(|held| held.0.try_clone()).transpose()?;
        assert!(copy.is_some());
        assert!(Held::alone(&path, created)?.is_none());
        drop(held);
        assert!(Held::alone(&path, created)?.is_some());
        drop(copy);
        fs::remove_file(path)
    }

    #[test]
    fn a_lock_file_removed_before_it_was_locked_is_not_the_one_held() -> io::Result<()> {
        let path = place("frameworks-held-removed-");
        let opened = Cell::new(0);
        let held = Held::alone(&path, |path| {
            let file = created(path)?;
            if opened.replace(opened.get() + 1) == 0 {
                fs::remove_file(path)?;
            }
            Ok(file)
        })?;
        assert_eq!(opened.get(), 2);
        assert!(held.is_some());
        assert!(
            Held::alone(&path, created)?.is_none(),
            "what is there is held"
        );
        drop(held);
        fs::remove_file(path)
    }
}
