//! What the classes of a project's scripts were read from. The engine tells
//! them by running the project, so a library made with that answer is admitted
//! only while the files the answer came from are as they were.

use compiler::Fnv;
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const CHANGED: &str =
    "A script of the project changed while it was being looked at or built. Build again.";
const SETTINGS: &str = "project.godot";
/// Descriptors name the native libraries that add classes.
const DESCRIPTOR: &str = "gdextension";
const LOOKED: [&str; 4] = ["gd", "cs", "uid", DESCRIPTOR];

/// Every file a project says its classes in, with what each holds. A library a
/// descriptor names and nobody has is recorded as absent: the engine loads only
/// the one for where it runs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::studio) struct Sources {
    root: PathBuf,
    files: Vec<(PathBuf, Option<u64>)>,
}

fn told(path: &Path, error: &io::Error) -> String {
    let path = crate::storage::display(path);
    ["Cannot read ", &path, ": ", &error.to_string()].concat()
}

fn sum(path: &Path, cancel: &AtomicBool) -> io::Result<Option<u64>> {
    let mut file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut sum = Fnv::new();
    let mut chunk = vec![0; 1 << 16];
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let read = file.read(&mut chunk)?;
        if read == 0 {
            return Ok(Some(sum.finish()));
        }
        sum.feed(chunk.get(..read).ok_or(io::ErrorKind::InvalidData)?);
    }
}

/// The Windows libraries the descriptor at `path` names.
fn libraries(root: &Path, path: &Path, text: &str) -> Vec<PathBuf> {
    let lines = text.lines().map(str::trim);
    let listed = lines.skip_while(|line| *line != "[libraries]").skip(1);
    let listed = listed.take_while(|line| !line.starts_with('['));
    let windows = listed.filter_map(|line| {
        let (features, place) = line.split_once('=')?;
        let features = features.trim();
        let other = ["x86_32", "arm64", "arm32"];
        let ours = features.split('.').any(|feature| feature == "windows")
            && !features.split('.').any(|feature| other.contains(&feature));
        ours.then(|| place.trim().trim_matches('"'))
    });
    let beside = match path.parent() {
        Some(folder) => folder,
        None => Path::new(""),
    };
    let placed = windows.map(|place| match place.strip_prefix("res://") {
        Some(inside) => root.join(inside),
        None => beside.join(place),
    });
    placed.collect()
}

impl Sources {
    /// The files of the project in `root` as they are now.
    pub(in crate::studio) fn capture(root: &Path, cancel: &AtomicBool) -> Result<Self, String> {
        let listed = builder::project_files(root, &LOOKED, cancel);
        let mut paths: BTreeSet<PathBuf> = listed
            .map_err(|error| told(root, &error))?
            .into_iter()
            .collect();
        paths.insert(root.join(SETTINGS));
        let mut named = Vec::new();
        for path in &paths {
            let descriptor = path
                .extension()
                .is_some_and(|held| held.eq_ignore_ascii_case(DESCRIPTOR));
            if descriptor {
                let text = fs::read_to_string(path).map_err(|error| told(path, &error))?;
                named.extend(libraries(root, path, &text));
            }
        }
        paths.extend(named);
        let files = paths.into_iter().map(|path| {
            let held = sum(&path, cancel).map_err(|error| told(&path, &error))?;
            Ok((path, held))
        });
        Ok(Self {
            root: root.to_path_buf(),
            files: files.collect::<Result<_, String>>()?,
        })
    }

    /// Whether they are still so, or why the library is not to be used.
    pub(in crate::studio) fn holds(&self, cancel: &AtomicBool) -> Result<(), String> {
        if Self::capture(&self.root, cancel)? == *self {
            Ok(())
        } else {
            Err(String::from(CHANGED))
        }
    }
}

#[cfg(test)]
mod tests;
