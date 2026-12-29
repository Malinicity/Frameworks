//! Whether a path of a project is spelled in the case the disk has: Windows finds a file by any
//! case, and an exported game, where case tells names apart, does not.

use std::path::{Path, PathBuf};
use std::{fs, io};

/// What the disk calls the nearest of `relative` under `root` that is there, from the root,
/// or `None` when that is outside it.
pub(crate) fn nearest_on_disk(root: &Path, relative: &str) -> io::Result<Option<PathBuf>> {
    let canonical = fs::canonicalize(root)?;
    // Joined to the root as given: a canonical one takes each name to the letter, and
    // Windows would no longer read `addons.` as `addons`.
    let path = root.join(relative);
    let there = path
        .ancestors()
        .find_map(|held| fs::canonicalize(held).ok());
    let inside = there
        .as_deref()
        .and_then(|held| held.strip_prefix(&canonical).ok());
    Ok(inside.map(Path::to_path_buf))
}

/// Whether what is there of `relative` under `root` is spelled as the disk spells it. What is
/// not there yet is judged by the folders that are, so this does not say that it exists.
pub fn spelled_as_on_disk(root: &Path, relative: &str) -> bool {
    let nearest = nearest_on_disk(root, relative).ok().flatten();
    nearest.is_some_and(|held| Path::new(relative).starts_with(held))
}
