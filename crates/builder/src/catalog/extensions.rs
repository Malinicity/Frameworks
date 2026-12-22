//! The native extensions a project names, gathered to be laid out in the temporary project the
//! catalog is asked in. Nothing else of the project goes there: its settings, autoloads, plugins
//! and main scene stay where they are, so that looking at a project runs none of its own logic.

use crate::project_files;
use crate::store::StoreError;
use compiler::Fnv;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const DESCRIPTOR: &str = "gdextension";
const SETTINGS: &str = "project.godot";
/// The names the temporary project keeps for itself.
const RESERVED: [&str; 6] = [
    "frameworks_tools.dll",
    "frameworks_tools.gdextension",
    "run.tscn",
    SETTINGS,
    "frameworks_development.dll",
    "frameworks_development.gdextension",
];
/// The most one library of a project may weigh.
const LARGEST: u64 = 1 << 30;
/// Tags of a library that is not the one of this system and processor.
const ELSEWHERE: [&str; 9] = [
    "linux", "linuxbsd", "macos", "android", "ios", "web", "x86_32", "arm64", "arm32",
];

/// A file a descriptor names, and whether the engine cannot load the extension without it.
struct Named {
    path: PathBuf,
    needed: bool,
}

#[cfg(test)]
mod tests;

/// The libraries the descriptor at `path` names that this system may load: its own, those named
/// for no system, and what they need beside them.
pub fn libraries(root: &Path, path: &Path, text: &str) -> Vec<PathBuf> {
    named(root, path, text)
        .into_iter()
        .map(|held| held.path)
        .collect()
}

fn named(root: &Path, path: &Path, text: &str) -> Vec<Named> {
    let section = |name: &'static str| {
        let lines = text.lines().map(str::trim);
        let after = lines.skip_while(move |line| *line != name).skip(1);
        after.take_while(|line| !line.starts_with('['))
    };
    let listed = section("[libraries]").filter_map(|line| {
        let (features, place) = line.split_once('=')?;
        let mut features = features.trim().split('.');
        let ours = !features.any(|feature| ELSEWHERE.contains(&feature));
        ours.then(|| (place.trim().trim_matches('"'), false))
    });
    // Every library named in any of the lists: one too many is only read.
    let needed = section("[dependencies]")
        .flat_map(|line| line.split('"').skip(1).step_by(2))
        .filter(|name| name.to_ascii_lowercase().ends_with(".dll"))
        .map(|name| (name, true));
    let beside = match path.parent() {
        Some(folder) => folder,
        None => Path::new(""),
    };
    let placed = listed.chain(needed).map(|(place, needed)| Named {
        path: match place.strip_prefix("res://") {
            Some(inside) => root.join(inside),
            None => beside.join(place),
        },
        needed,
    });
    placed.collect()
}

/// What the engine is given of a project's extensions, and a digest of every byte of it.
#[derive(Debug)]
pub struct Inputs {
    /// `(source, name inside the project)` of every file, descriptors included.
    files: Vec<(PathBuf, String)>,
    /// The descriptors, as the engine names them.
    descriptors: Vec<String>,
    digest: u64,
}

fn refuse(why: &str, path: &Path) -> StoreError {
    StoreError::Rejected([why, ": ", &path.to_string_lossy()].concat())
}

/// The name of `path` inside `root`, with `/`, or why it is not a file the engine may be given.
fn inside(root: &Path, path: &Path) -> Result<String, StoreError> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| refuse("an extension file lies outside the project", path))?;
    let mut parts = Vec::new();
    for part in relative.components() {
        match part {
            Component::Normal(name) => parts.push(name.to_string_lossy().into_owned()),
            _ => return Err(refuse("an extension file has an irregular path", path)),
        }
    }
    let name = parts.join("/");
    let held = name.to_ascii_lowercase();
    if RESERVED.contains(&held.as_str()) || held.starts_with(".godot/") {
        return Err(refuse(
            "an extension file collides with the tools' project",
            path,
        ));
    }
    Ok(name)
}

/// The extensions of the project in `root`: every descriptor, the libraries of this system and
/// what they need, except the descriptors named in `skip`. A library of another system that is not
/// here is not asked for; one of this system that is not here, or a dependency, is a reason to
/// refuse.
pub fn gather(root: &Path, cancel: &AtomicBool, skip: &[&str]) -> Result<Inputs, StoreError> {
    let mut descriptors = project_files(root, &[DESCRIPTOR], cancel)?;
    descriptors.retain(|path| {
        let name = path
            .file_name()
            .map(|held| held.to_string_lossy().to_ascii_lowercase());
        name.is_none_or(|name| !skip.contains(&name.as_str()))
    });
    let mut files = BTreeSet::new();
    let mut names = Vec::new();
    let mut hash = Fnv::new();
    for descriptor in &descriptors {
        let text = fs::read_to_string(descriptor)?;
        let name = inside(root, descriptor)?;
        names.push(["res://", &name].concat());
        let mut present = false;
        let mut wanted = false;
        for held in named(root, descriptor, &text) {
            wanted = wanted || !held.needed;
            match fs::symlink_metadata(&held.path) {
                Ok(meta) if meta.is_file() => {
                    // What a library needs beside it does not stand in for it.
                    present = present || !held.needed;
                    files.insert(held.path);
                }
                Ok(_) => {
                    return Err(refuse(
                        "an extension library is not a plain file",
                        &held.path,
                    ));
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    if held.needed {
                        return Err(refuse(
                            "a dependency of an extension is missing",
                            &held.path,
                        ));
                    }
                }
                Err(error) => return Err(error.into()),
            }
        }
        if wanted && !present {
            return Err(refuse(
                "no library of an extension exists for this system",
                descriptor,
            ));
        }
        files.insert(descriptor.clone());
    }
    let mut listed = Vec::new();
    for source in files {
        if cancel.load(Ordering::Acquire) {
            return Err(crate::run::Failure::Cancelled.into());
        }
        let meta = fs::symlink_metadata(&source)?;
        if !meta.is_file() || meta.len() > LARGEST {
            return Err(refuse(
                "an extension file is not a plain file of a fair size",
                &source,
            ));
        }
        let name = inside(root, &source)?;
        hash.blob(name.as_bytes());
        hash.blob(&fs::read(&source)?);
        listed.push((source, name));
    }
    Ok(Inputs {
        files: listed,
        descriptors: names,
        digest: hash.finish(),
    })
}

impl Inputs {
    /// What the engine reads at startup to load them: the descriptors, as `res://` paths.
    pub fn descriptors(&self) -> Vec<&str> {
        self.descriptors.iter().map(String::as_str).collect()
    }

    /// A digest of the names and bytes: another one asks the engine again.
    pub fn digest(&self) -> u64 {
        self.digest
    }

    /// The files, at the same places, in the temporary project `scratch`.
    pub fn place(&self, scratch: &Path) -> Result<(), StoreError> {
        let mut hash = Fnv::new();
        for (source, name) in &self.files {
            let bytes = fs::read(source)?;
            hash.blob(name.as_bytes());
            hash.blob(&bytes);
            let target = scratch.join(name);
            if let Some(folder) = target.parent() {
                fs::create_dir_all(folder)?;
            }
            crate::paths::new_file(&target, &bytes)?;
        }
        // What was laid out is what was looked at.
        if hash.finish() == self.digest {
            Ok(())
        } else {
            Err(StoreError::Refused(
                "an extension file changed while it was being copied",
            ))
        }
    }
}
