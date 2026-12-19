//! Preserve the exact file displaced from the shared engine list.
//! The project guard serializes installers. Other writers need not take it.
use super::{
    RESOURCE, TEXT,
    formats::Leaf,
    transaction::{Step, Target},
};
use crate::paths;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

// Old journals could contain a full input, two CRLFs and one resource.
pub(super) const RECOVERY_LIMIT: u64 = TEXT + RESOURCE.len() as u64 + 4;

fn keep_readable(path: &Path) -> io::Result<File> {
    paths::ordinary(path, false)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Readers and renames are allowed while in-place writes are denied.
        const READ_DELETE: u32 = 1 | 4;
        options.share_mode(READ_DELETE);
    }
    options
        .open(path)
        .map_err(|error| paths::told(error, "hold", &[path]))
}

fn conflict() -> io::Error {
    io::Error::other("extension list changed externally; kept the journal and displaced bytes")
}

impl Target {
    fn saved_list(&self) -> PathBuf {
        self.owned.join("state").join("list.displaced")
    }

    pub(super) fn clean_start(&self) -> io::Result<()> {
        if paths::present(&self.saved_list())? {
            return Err(conflict());
        }
        Ok(())
    }

    /// Called with a durable journal. A competing creator always wins.
    pub(super) fn change_list(
        &self,
        before: Option<&[u8]>,
        after: Option<&[u8]>,
        cut: &dyn Fn(Step) -> io::Result<()>,
    ) -> io::Result<()> {
        if before == after {
            return Ok(());
        }
        self.clean_start()?;
        let state = self.owned.join("state");
        let saved = self.saved_list();
        if let Some(expected) = before {
            if paths::read(&self.list, RECOVERY_LIMIT)?.as_deref() != Some(expected) {
                return Err(conflict());
            }
            cut(Step::ListCompared)?;
            let _guard = keep_readable(&self.list)?;
            paths::rename(&self.list, &saved)?;
            cut(Step::ListMoved)?;
            if paths::read(&saved, RECOVERY_LIMIT)?.as_deref() != Some(expected) {
                if !paths::present(&self.list)? {
                    paths::hard_link(&saved, &self.list)?;
                }
                return Err(conflict());
            }
            // Recreate through a new link only. Never overwrite a racing writer.
            if let Some(bytes) = after {
                paths::replace(&self.list, &state, None, Some(bytes))?;
            }
            if paths::read(&self.list, RECOVERY_LIMIT)?.as_deref() != after
                || paths::read(&saved, RECOVERY_LIMIT)?.as_deref() != before
            {
                return Err(conflict());
            }
            paths::remove_file(&saved)?;
        } else if let Some(bytes) = after {
            paths::replace(&self.list, &state, None, Some(bytes))?;
        }
        Ok(())
    }

    /// A cut while the old name was displaced can occur in either direction.
    pub(super) fn settle_list(&self, leaf: &Leaf) -> io::Result<()> {
        let saved = self.saved_list();
        if !paths::present(&saved)? {
            return Ok(());
        }
        let _guard = keep_readable(&saved)?;
        let data = paths::read(&saved, RECOVERY_LIMIT)?;
        let current = paths::read(&self.list, RECOVERY_LIMIT)?;
        if data != leaf.before && data != leaf.after {
            if current.is_none() {
                paths::hard_link(&saved, &self.list)?;
            }
            return Err(conflict());
        }
        if current.is_none() {
            // The installation is not committed while the list has no name.
            if let Some(bytes) = &leaf.before {
                paths::replace(&self.list, &self.owned.join("state"), None, Some(bytes))?;
            }
        } else if current != leaf.before && current != leaf.after {
            return Err(conflict());
        }
        paths::remove_file(&saved)
    }
}
