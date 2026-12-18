//! Personal preferences, kept in the user's state folder and never in
//! documents: how the interface looks, and where the engine and the user's
//! own project are.

use super::{Disk, Expect, Fs as _, StoreError, disk, publish};
use crate::theme::Contrast;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

const HEAD: &str = "frameworks-preferences 1";
const MAX_BYTES: usize = 4096;

/// What the user chose. Every field is optional by nature: what was never
/// chosen is the approved default, which for the engine and the project is
/// whatever the environment says.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Preferences {
    pub contrast: Contrast,
    /// The Godot executable the game is built against and run with.
    pub engine: Option<PathBuf>,
    /// The engine project Run starts; none runs the editor's own sandbox.
    pub project: Option<PathBuf>,
}

/// The stored choices. Anything missing or unreadable is the default, and a
/// line that is not understood is left out rather than trusted.
pub fn read(file: &Path) -> Preferences {
    let Ok(bytes) = Disk.read(file, MAX_BYTES) else {
        return Preferences::default();
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return Preferences::default();
    };
    let mut lines = text.lines();
    if lines.next() != Some(HEAD) {
        return Preferences::default();
    }
    let mut held = Preferences::default();
    for line in lines {
        match line.split_once(' ') {
            Some(("contrast", "high")) => held.contrast = Contrast::High,
            Some(("engine", path)) if !path.is_empty() => held.engine = Some(PathBuf::from(path)),
            Some(("project", path)) if !path.is_empty() => {
                held.project = Some(PathBuf::from(path));
            }
            _ => {}
        }
    }
    held
}

/// The one line a path is stored as, or why it cannot be.
fn stored(path: &Path) -> Result<&str, StoreError> {
    match path.to_str() {
        Some(text) if !text.contains(['\n', '\r']) => Ok(text),
        _ => Err(StoreError::InvalidPath),
    }
}

pub fn write(file: &Path, preferences: &Preferences) -> Result<(), StoreError> {
    let mut text = [HEAD, "\ncontrast "].concat();
    text.push_str(match preferences.contrast {
        Contrast::Standard => "standard",
        Contrast::High => "high",
    });
    text.push('\n');
    for (name, path) in [
        ("engine ", &preferences.engine),
        ("project ", &preferences.project),
    ] {
        if let Some(path) = path {
            text.push_str(name);
            text.push_str(stored(path)?);
            text.push('\n');
        }
    }
    let folder = file.parent().ok_or(StoreError::InvalidPath)?;
    std::fs::create_dir_all(folder).map_err(|error| disk::classify(&error))?;
    publish(&Disk, file, text.as_bytes(), Expect::Owned)
        .map(|_| ())
        .map_err(|failed| failed.error)
}
