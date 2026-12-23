//! The native extensions a project names, gathered to be laid out in the temporary project the
//! catalog is asked in. Nothing else of the project goes there: its settings, autoloads, plugins
//! and main scene stay where they are, so that looking at a project runs none of its own logic.

use crate::install::{EXT, OWNED};
use crate::paths;
use crate::project::{Entry, Section, Text, dependencies, library, unquoted};
use crate::project_files;
use crate::run::Failure;
use crate::store::StoreError;
use compiler::Fnv;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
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
/// The most one descriptor may weigh.
const TEXT: u64 = 1 << 20;
/// How much of a library is read at once.
const CHUNK: usize = 1 << 16;
/// The features of the editor build when it runs a project, which is how the engine is asked.
const FEATURES: [&str; 9] = [
    "windows",
    "x86_64",
    "64",
    "pc",
    "single",
    "threads",
    "editor",
    "editor_runtime",
    "debug",
];
const PLATFORM: &str = "windows x86_64, editor debug";

#[cfg(test)]
mod tests;

/// One file as it was admitted.
#[derive(Debug)]
struct Held {
    source: PathBuf,
    /// Its name inside the project, with `/`.
    name: String,
    size: u64,
    digest: u64,
}

/// What the engine is given of a project's extensions, and a digest of every byte of it.
#[derive(Debug)]
pub struct Inputs {
    files: Vec<Held>,
    /// The descriptors, as the engine names them.
    descriptors: Vec<String>,
    digest: u64,
}

fn refuse(why: &str, path: &Path) -> StoreError {
    StoreError::Rejected([why, ": ", &path.to_string_lossy()].concat())
}

fn told(why: &str, path: &Path, line: usize) -> StoreError {
    let path = path.to_string_lossy();
    let line = line.to_string();
    StoreError::Rejected([why, ": ", &path, ":", &line, " (", PLATFORM, ")"].concat())
}

/// The name of `path` inside `root`, with `/`, when it is a plain file in plain folders that the
/// engine may be given; nothing when it is not there.
fn inside(root: &Path, path: &Path) -> Result<Option<String>, StoreError> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| refuse("an extension file lies outside the project", path))?;
    if paths::plain(relative).is_err() {
        return Err(refuse("an extension file has an irregular path", path));
    }
    let parts: Vec<_> = relative.components().collect();
    let mut at = root.to_path_buf();
    for (place, part) in parts.iter().enumerate() {
        at.push(part);
        match paths::ordinary(&at, place + 1 < parts.len()) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(refuse("an extension library is not a plain file", &at)),
        }
    }
    let spelled: Vec<_> = parts
        .iter()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    let name = spelled.join("/");
    let held = name.to_ascii_lowercase();
    if RESERVED.contains(&held.as_str()) || held.starts_with(".godot/") {
        return Err(refuse(
            "an extension file collides with the tools' project",
            path,
        ));
    }
    Ok(Some(name))
}

/// The keys of a dictionary as a descriptor writes it: the files. What a key maps to is where
/// an export copies it, which is not a file to look for.
fn keys(dictionary: &str) -> Option<Vec<String>> {
    let inner = dictionary.trim().strip_prefix('{')?.strip_suffix('}')?;
    let mut parts = inner.split('"');
    parts.next()?;
    let mut found = Vec::new();
    while let Some(quoted) = parts.next() {
        if parts.next()?.trim_start().starts_with(':') {
            found.push(quoted.to_owned());
        }
    }
    Some(found)
}

fn resolved(root: &Path, descriptor: &Path, place: &str) -> PathBuf {
    match place.strip_prefix("res://") {
        Some(inside) => root.join(inside),
        None => descriptor
            .parent()
            .map_or_else(|| PathBuf::from(place), |folder| folder.join(place)),
    }
}

fn twice(text: &Text, section: &Section) -> Option<usize> {
    let entries = &section.entries;
    let again = entries.iter().enumerate().find(|(at, entry)| {
        let same = |held: &Entry| text.at(&held.key) == text.at(&entry.key);
        entries.iter().take(*at).any(same)
    });
    again.map(|(_, entry)| text.line(&entry.key))
}

/// What the descriptor at `path` has this engine load: the one library, then what that needs
/// beside it, each with the line that names it.
fn named(root: &Path, path: &Path, source: String) -> Result<Vec<(PathBuf, usize)>, StoreError> {
    let text = Text::read(source)
        .map_err(|broken| told("the descriptor cannot be read", path, broken.0))?;
    let has = |tag: &str| FEATURES.contains(&tag);
    let missing = "no library of an extension exists for this system";
    let Some(libraries) = text.section("libraries") else {
        return Err(told(missing, path, 1));
    };
    if let Some(line) = twice(&text, libraries) {
        return Err(told(
            "an entry of the descriptor is written twice",
            path,
            line,
        ));
    }
    let head = text.line(&libraries.tag);
    let Some(chosen) = library(&text, libraries, has) else {
        return Err(told(missing, path, head));
    };
    let line = text.line(&chosen.key);
    let place = unquoted(text.at(&chosen.value)).filter(|place| !place.is_empty());
    let place = place.ok_or_else(|| told("a library entry is not a path", path, line))?;
    let mut found = vec![(resolved(root, path, &place), line)];
    let beside = text.section("dependencies");
    let beside = beside.and_then(|held| dependencies(&text, held, has));
    if let Some(entry) = beside {
        let line = text.line(&entry.key);
        let places = keys(text.at(&entry.value));
        let places = places.ok_or_else(|| told("the dependencies cannot be read", path, line))?;
        let placed = places.iter().map(|held| (resolved(root, path, held), line));
        found.extend(placed);
    }
    Ok(found)
}

/// The size and digest of the file at `source`, read by parts, and each part written to `into`.
fn stream(
    source: &Path,
    cancel: &AtomicBool,
    mut into: Option<&mut fs::File>,
) -> Result<(u64, u64), StoreError> {
    let mut file = fs::File::open(source)?;
    let mut chunk = vec![0_u8; CHUNK];
    let (mut size, mut hash) = (0_u64, Fnv::new());
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled.into());
        }
        let read = file.read(&mut chunk)?;
        let Some(bytes) = chunk.get(..read).filter(|bytes| !bytes.is_empty()) else {
            return Ok((size, hash.finish()));
        };
        size += read as u64;
        if size > LARGEST {
            return Err(refuse("an extension file is larger than allowed", source));
        }
        hash.feed(bytes);
        if let Some(into) = into.as_mut() {
            into.write_all(bytes)?;
        }
    }
}

/// The extensions of the project in `root`: every descriptor but those named in `skip`, the
/// library the engine takes of each and what that needs. A descriptor whose library for this
/// engine cannot be told or is not there is a reason to refuse. The game's own library is one of
/// them, so that the classes of the cores it holds are offered; it stays out of the digest, which
/// a build would otherwise change.
pub fn gather(root: &Path, cancel: &AtomicBool, skip: &[&str]) -> Result<Inputs, StoreError> {
    let mut descriptors = project_files(root, &[DESCRIPTOR], cancel)?;
    // What the engine keeps as built is not among the files of the project.
    let built = root.join(OWNED).join(EXT);
    if built.is_file() {
        descriptors.push(built);
    }
    descriptors.retain(|path| {
        let name = path
            .file_name()
            .map(|held| held.to_string_lossy().to_ascii_lowercase());
        name.is_none_or(|name| !skip.contains(&name.as_str()))
    });
    // By the name Windows knows them, so that one file is taken once.
    let mut files = BTreeMap::new();
    let mut names = Vec::new();
    for descriptor in &descriptors {
        let mut source = String::new();
        let file = fs::File::open(descriptor)?;
        file.take(TEXT).read_to_string(&mut source)?;
        let mut hash = Fnv::new();
        hash.feed(source.as_bytes());
        let size = source.len() as u64;
        let name = inside(root, descriptor)?;
        let name = name.ok_or_else(|| refuse("a descriptor went away", descriptor))?;
        names.push(["res://", &name].concat());
        let needed = named(root, descriptor, source)?;
        for (place, (path, line)) in needed.into_iter().enumerate() {
            let Some(name) = inside(root, &path)? else {
                let why = if place == 0 {
                    "the library of an extension is missing"
                } else {
                    "a dependency of an extension is missing"
                };
                let why = [why, " ", &path.to_string_lossy()].concat();
                return Err(told(&why, descriptor, line));
            };
            let key = name.to_lowercase();
            if files.contains_key(&key) {
                continue;
            }
            let (size, digest) = stream(&path, cancel, None)?;
            let held = Held {
                source: path,
                name,
                size,
                digest,
            };
            files.insert(key, held);
        }
        let held = Held {
            source: descriptor.clone(),
            name: name.clone(),
            size,
            digest: hash.finish(),
        };
        files.insert(name.to_lowercase(), held);
    }
    let files: Vec<Held> = files.into_values().collect();
    let mut whole = Fnv::new();
    for held in &files {
        if held.name.split('/').next() == Some(OWNED) {
            continue;
        }
        whole.blob(held.name.as_bytes());
        whole.number(u128::from(held.size));
        whole.number(u128::from(held.digest));
    }
    Ok(Inputs {
        files,
        descriptors: names,
        digest: whole.finish(),
    })
}

impl Inputs {
    /// What the engine reads at startup to load them: the descriptors, as `res://` paths.
    pub fn descriptors(&self) -> Vec<&str> {
        self.descriptors.iter().map(String::as_str).collect()
    }

    /// The files inside the project, descriptors included, with `/`.
    pub fn names(&self) -> Vec<&str> {
        self.files.iter().map(|held| held.name.as_str()).collect()
    }

    /// A digest of the names and bytes: another one asks the engine again.
    pub fn digest(&self) -> u64 {
        self.digest
    }

    /// The files, at the same places, in the temporary project `scratch`: the bytes that were
    /// admitted, or a refusal.
    pub fn place(&self, scratch: &Path) -> Result<(), StoreError> {
        let idle = AtomicBool::new(false);
        for held in &self.files {
            let target = scratch.join(&held.name);
            if let Some(folder) = target.parent() {
                fs::create_dir_all(folder)?;
            }
            let mut file = fs::File::options()
                .write(true)
                .create_new(true)
                .open(&target)?;
            let copied = stream(&held.source, &idle, Some(&mut file))?;
            if copied != (held.size, held.digest) {
                drop(file);
                fs::remove_file(&target)?;
                return Err(StoreError::Refused(
                    "an extension file changed while it was being copied",
                ));
            }
        }
        Ok(())
    }
}
