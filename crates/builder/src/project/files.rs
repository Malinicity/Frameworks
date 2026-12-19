//! The files of an engine project that belong to the game.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// A folder with this file is not part of the engine project.
pub const IGNORED: &str = ".gdignore";
/// How deep the folders of a project are followed, and how much is listed.
const DEPTH: usize = 64;
const ENTRIES: usize = 1 << 20;

/// Whether a folder of this name is not looked into: the engine's own, and
/// the one the built library is kept in.
pub fn is_skipped(name: &str) -> bool {
    name.starts_with('.') || name.eq_ignore_ascii_case(crate::install::OWNED)
}

fn told(path: &Path, error: &io::Error) -> io::Error {
    let place = crate::paths::presentation(path.to_path_buf());
    let text = [&place.to_string_lossy(), ": ", &error.to_string()].concat();
    io::Error::new(error.kind(), text)
}

/// Every file of the project in `root` with one of `extensions`, in a stable
/// order. Links are not followed: what they lead to inside the project is
/// found where it is.
pub fn project_files(
    root: &Path,
    extensions: &[&str],
    cancel: &AtomicBool,
) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut folders = Vec::from([(root.to_path_buf(), 0)]);
    let mut listed = 0;
    while let Some((folder, depth)) = folders.pop() {
        if cancel.load(Ordering::Acquire) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if folder.join(IGNORED).exists() {
            continue;
        }
        for entry in fs::read_dir(&folder).map_err(|error| told(&folder, &error))? {
            let entry = entry.map_err(|error| told(&folder, &error))?;
            listed += 1;
            if listed > ENTRIES || depth > DEPTH {
                return Err(io::Error::other(
                    "The project folder is too large to look through",
                ));
            }
            let kind = entry.file_type().map_err(|error| told(&folder, &error))?;
            let path = entry.path();
            let extension = path.extension();
            if kind.is_dir() && !is_skipped(&entry.file_name().to_string_lossy()) {
                folders.push((path, depth + 1));
            } else if kind.is_file()
                && extension.is_some_and(|held| {
                    extensions
                        .iter()
                        .any(|wanted| held.eq_ignore_ascii_case(wanted))
                })
            {
                files.push(path);
            }
        }
    }
    files.sort_unstable();
    Ok(files)
}

/// What the engine calls the file at `path` of the project in `root`.
pub(super) fn place(root: &Path, path: &Path) -> String {
    let inside = path.strip_prefix(root).map_or(path, |held| held);
    let parts = inside.components();
    let parts: Vec<_> = parts
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    ["res://", &parts.join("/")].concat()
}
