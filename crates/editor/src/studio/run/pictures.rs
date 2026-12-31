//! Where an unattended run keeps the pictures it is asked for: beside its log,
//! in the folder of the editor and never in the project; and how its engine is
//! started to draw them without a window anyone sees.

use crate::storage;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long the pictures of a run are kept.
const KEPT: Duration = Duration::from_secs(24 * 60 * 60);

/// A new folder under `state` for the pictures of one run. Those of runs of
/// more than a day ago are removed.
pub(crate) fn picture_folder(state: &Path) -> std::io::Result<PathBuf> {
    let held = state.join("run-images");
    std::fs::create_dir_all(&held)?;
    for entry in std::fs::read_dir(&held)?.flatten() {
        let changed = entry.metadata().and_then(|held| held.modified());
        let age = changed.ok().and_then(|held| held.elapsed().ok());
        if age.is_some_and(|held| held > KEPT) {
            // What cannot be removed stays for a later run to try.
            drop(std::fs::remove_dir_all(entry.path()));
        }
    }
    let dir = held.join(storage::nonce().to_string());
    std::fs::create_dir(&dir)?;
    Ok(dir)
}

/// The arguments of the engine: it draws with the renderer of the project into
/// a window that is on no screen, and nobody hears it.
pub(super) fn engine() -> impl Iterator<Item = OsString> {
    let unseen = builder::UNSEEN_WINDOW.into_iter();
    unseen
        .chain(["--audio-driver", "Dummy"])
        .map(OsString::from)
}

/// The argument that tells the game where to write them.
pub(super) fn argument(folder: &Path) -> OsString {
    let mut said = OsString::from("--frameworks-images=");
    said.push(folder);
    said
}
