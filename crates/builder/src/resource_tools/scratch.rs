//! The temporary project a tool runs in: the library of the tools, the extensions of the project
//! that the tool needs, and a copy of the scene it looks at with what that scene names. The
//! project itself is only read, and what was read is remembered as it was.

use super::moves::{external, folder_of, resolved};
use crate::catalog::extensions;
use crate::development;
use crate::paths;
use crate::project::unquoted;
use crate::store::{Generation, StoreError};
use compiler::Fnv;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

const LIBRARY: &str = "frameworks_tools.dll";
const DESCRIPTOR: &str = "frameworks_tools.gdextension";
const DESCRIPTION: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = \"4.8\"\nreloadable = false\n\n[libraries]\nwindows.debug.x86_64 = \"res://frameworks_tools.dll\"\nwindows.release.x86_64 = \"res://frameworks_tools.dll\"\n";
/// The library of the game that was built last, as the copy of a scene loads it.
const BUILT_LIBRARY: &str = "frameworks_built.dll";
const BUILT_DESCRIPTOR: &str = "frameworks_built.gdextension";
const BUILT: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = \"4.8\"\nreloadable = false\n\n[libraries]\nwindows.debug.x86_64 = \"res://frameworks_built.dll\"\nwindows.release.x86_64 = \"res://frameworks_built.dll\"\n";
/// The most that is copied for one run.
const FILES: usize = 4096;
const BYTES: u64 = 512 << 20;
/// Resources a tool can change: their bytes are kept, the rest only by size and digest.
const EDITABLE: [&str; 4] = [".res", ".scn", ".tres", ".tscn"];
/// Resources of text, whose dependencies are read from them.
const TEXT: [&str; 2] = [".tres", ".tscn"];
/// An installed library of the tools is never loaded: a tool brings its own, and composing a scene
/// runs none.
const TOOLS: [&str; 1] = ["frameworks_tools.gdextension"];
/// Nor the game's, beside tools that link the cores: both libraries would register the classes of
/// the cores. Every other copy loads it, for the classes the nodes of a scene are of.
const BOTH: [&str; 2] = [
    "frameworks_game.gdextension",
    "frameworks_tools.gdextension",
];

fn rejected(why: &str, what: &str) -> StoreError {
    StoreError::Rejected([why, ": ", what].concat())
}

/// `res://a/b` as `a/b`.
pub(super) fn relative(name: &str) -> Result<String, StoreError> {
    let inside = name.strip_prefix("res://").filter(|held| !held.is_empty());
    let inside = inside.ok_or_else(|| rejected("Not a file of the project", name))?;
    let clean = inside
        .split('/')
        .all(|part| !part.is_empty() && part != "." && part != ".." && !part.contains(['\\', ':']));
    if !clean {
        return Err(rejected("Not a file of the project", name));
    }
    Ok(inside.to_owned())
}

/// Where `relative` is in the project, reached through folders of its own: a link or a junction
/// leads elsewhere, so nothing is read through one.
pub(super) fn held_in(project: &Path, relative: &str) -> Result<PathBuf, StoreError> {
    paths::contained(project, relative).map_err(|error| {
        let what = [relative, " (", &error.to_string(), ")"].concat();
        rejected("Not a file of the project", &what)
    })
}

/// What one file of the project was when it was read.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Held {
    /// A resource the tool may change, with the bytes that were copied.
    Editable(Arc<Vec<u8>>),
    /// A file that is only read.
    Read {
        size: u64,
        sum: u64,
    },
    Absent,
}

/// Whether `name` has one of `endings`, in any case: the engine tells a file's kind so.
fn ends_in(name: &str, endings: &[&str]) -> bool {
    let lower = name.to_ascii_lowercase();
    endings.iter().any(|end| lower.ends_with(end))
}

fn sum_of(bytes: &[u8]) -> u64 {
    let mut sum = Fnv::new();
    sum.feed(bytes);
    sum.finish()
}

/// Everything a run read of the project, as it was.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Inventory {
    files: BTreeMap<String, Held>,
    /// The digest of the descriptors and libraries of the project's extensions, and which
    /// descriptors were left out of them.
    extensions: Option<(u64, &'static [&'static str])>,
    bytes: u64,
}

impl Inventory {
    /// The files that were there and were copied, as `a/b`.
    pub(crate) fn copied(&self) -> impl Iterator<Item = &str> {
        let there = self.files.iter().filter(|(_, held)| **held != Held::Absent);
        there.map(|(name, _)| name.as_str())
    }

    /// The bytes the tool was given of a resource it may change.
    pub(super) fn editable(&self, relative: &str) -> Option<&[u8]> {
        match self.files.get(relative) {
            Some(Held::Editable(bytes)) => Some(bytes),
            _ => None,
        }
    }

    /// Whether the project still is what was read, or the first thing that differs.
    pub(super) fn unchanged(&self, project: &Path, cancel: &AtomicBool) -> Result<(), String> {
        let changed = |what: &str| {
            [
                what,
                " changed since the tool looked at the project. Preview again",
            ]
            .concat()
        };
        for (name, held) in &self.files {
            let path = held_in(project, name).map_err(|_| changed(name))?;
            let now = match paths::present(&path) {
                Ok(true) => paths::read(&path, BYTES).map_err(|_| changed(name))?,
                Ok(false) => None,
                Err(_) => return Err(changed(name)),
            };
            let same = match (held, now) {
                (Held::Absent, None) => true,
                (Held::Editable(bytes), Some(now)) => **bytes == now,
                (Held::Read { size, sum }, Some(now)) => {
                    (now.len() as u64, sum_of(&now)) == (*size, *sum)
                }
                _ => false,
            };
            if !same {
                return Err(changed(name));
            }
        }
        if let Some((digest, skip)) = self.extensions {
            let now = extensions::gather(project, cancel, skip).map(|held| held.digest());
            if now.ok() != Some(digest) {
                return Err(changed("An extension of the project"));
            }
        }
        Ok(())
    }

    /// Remember a file that was read and not copied, when it is not already held.
    pub(super) fn note(&mut self, project: &Path, relative: &str) -> Result<(), StoreError> {
        if self.files.contains_key(relative) {
            return Ok(());
        }
        let bytes = paths::read(&held_in(project, relative)?, BYTES)?
            .ok_or_else(|| rejected("A scene of the project is missing", relative))?;
        let held = Held::Read {
            size: bytes.len() as u64,
            sum: sum_of(&bytes),
        };
        self.files.insert(relative.to_owned(), held);
        Ok(())
    }

    /// Copy a file into `scratch`, once: nothing when it was already copied.
    fn copy(
        &mut self,
        project: &Path,
        scratch: &Path,
        relative: &str,
    ) -> Result<Option<Arc<Vec<u8>>>, StoreError> {
        if self.files.contains_key(relative) {
            return Ok(None);
        }
        let source = held_in(project, relative)?;
        let bytes = paths::read(&source, BYTES)?
            .ok_or_else(|| rejected("A resource the tool needs is missing", relative))?;
        self.bytes += bytes.len() as u64;
        if self.bytes > BYTES || self.files.len() >= FILES {
            return Err(StoreError::Refused(
                "the scene needs more than a tool may copy",
            ));
        }
        let target = scratch.join(relative);
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder)?;
        }
        paths::new_file(&target, &bytes)?;
        let bytes = Arc::new(bytes);
        let held = if ends_in(relative, &EDITABLE) {
            Held::Editable(Arc::clone(&bytes))
        } else {
            Held::Read {
                size: bytes.len() as u64,
                sum: sum_of(&bytes),
            }
        };
        self.files.insert(relative.to_owned(), held);
        Ok(Some(bytes))
    }

    /// Copy a file that may not be there, and remember when it is not.
    fn optional(
        &mut self,
        project: &Path,
        scratch: &Path,
        relative: &str,
    ) -> Result<Option<Arc<Vec<u8>>>, StoreError> {
        if paths::present(&held_in(project, relative)?)? {
            return self.copy(project, scratch, relative);
        }
        self.files.insert(relative.to_owned(), Held::Absent);
        Ok(None)
    }
}

/// What a scene or a resource of text names, as `a/b` inside the project.
fn named(from: &str, source: &str) -> Result<Vec<String>, StoreError> {
    let paths = external(source)
        .ok_or_else(|| rejected("A resource of the project cannot be read", from))?;
    paths
        .iter()
        .filter(|path| !path.starts_with("uid://"))
        .map(|path| {
            let inside = resolved(folder_of(from), path)
                .ok_or_else(|| rejected("Not a file of the project", path))?;
            relative(&["res://", &inside].concat())
        })
        .collect()
}

/// The texts between quotes of `text`, as they are written, quotes and all. A quote after a
/// backslash is part of its text.
fn between_quotes(text: &str) -> impl Iterator<Item = &str> {
    let (mut open, mut escaped) = (None, false);
    text.char_indices().filter_map(move |(at, letter)| {
        let Some(start) = open else {
            open = (letter == '"').then_some(at);
            return None;
        };
        if escaped || letter == '\\' {
            escaped = !escaped;
            return None;
        }
        if letter != '"' {
            return None;
        }
        open = None;
        text.get(start..=at)
    })
}

/// The files the engine made of an imported one, which the `.import` record names. A record that
/// names one by steps leading elsewhere is refused.
pub(crate) fn imported(text: &str) -> Result<Vec<String>, StoreError> {
    let said = between_quotes(text).filter_map(unquoted);
    let made = said.filter(|part| part.starts_with("res://.godot/"));
    made.map(|part| relative(&part)).collect()
}

/// Copy the scene and what it names, however deep, with the sidecars of each.
pub(super) fn scene(project: &Path, scratch: &Path, scene: &str) -> Result<Inventory, StoreError> {
    let mut read = Inventory::default();
    follow(project, scratch, &mut read, vec![relative(scene)?])?;
    buses::lay(project, scratch, &mut read)?;
    Ok(read)
}

/// Copy the files a tool names and what they name. One that is not there is left
/// for the tool to find missing.
pub(crate) fn loads(
    project: &Path,
    scratch: &Path,
    read: &mut Inventory,
    named: &[String],
) -> Result<(), StoreError> {
    let mut waiting = Vec::new();
    for name in named.iter().filter(|name| name.starts_with("res://")) {
        let name = relative(name)?;
        if paths::present(&held_in(project, &name)?)? {
            waiting.push(name);
        } else {
            read.files.entry(name).or_insert(Held::Absent);
        }
    }
    follow(project, scratch, read, waiting)
}

fn follow(
    project: &Path,
    scratch: &Path,
    read: &mut Inventory,
    mut waiting: Vec<String>,
) -> Result<(), StoreError> {
    while let Some(next) = waiting.pop() {
        let Some(bytes) = read.copy(project, scratch, &next)? else {
            continue;
        };
        if ends_in(&next, &TEXT) {
            waiting.extend(named(&next, &String::from_utf8_lossy(&bytes))?);
        }
        if let Some(record) = read.optional(project, scratch, &[&next, ".import"].concat())? {
            for made in imported(&String::from_utf8_lossy(&record))? {
                read.optional(project, scratch, &made)?;
            }
        }
        read.optional(project, scratch, &[&next, ".uid"].concat())?;
        waiting.extend(models::pictures(project, &next, &bytes)?);
    }
    Ok(())
}

/// The library of the tools, verified against what was published, and the extensions of the
/// project, laid out in `scratch` with the development library. What the extensions were is kept
/// in `read`.
pub(super) fn lay(
    project: &Path,
    scratch: &Path,
    (generation, cores): (&Generation, bool),
    read: &mut Inventory,
    cancel: &AtomicBool,
) -> Result<(), StoreError> {
    placed(scratch, generation, (LIBRARY, DESCRIPTOR, DESCRIPTION))?;
    let lines = vec!["res://frameworks_tools.gdextension"];
    let skip: &'static [&'static str] = if cores { &BOTH } else { &TOOLS };
    extended(project, scratch, read, (skip, lines), cancel)
}

/// The library of `generation`, verified against what was published, under the names given.
fn placed(
    scratch: &Path,
    generation: &Generation,
    (library, descriptor, description): (&str, &str, &str),
) -> Result<(), StoreError> {
    generation.verify()?;
    let bytes = fs::read(generation.library())?;
    let held = &generation.manifest().library;
    if (bytes.len() as u64, sum_of(&bytes)) != (held.size, held.sum) {
        return Err(StoreError::Refused("the library changed while it was read"));
    }
    paths::new_file(&scratch.join(library), &bytes)?;
    paths::new_file(&scratch.join(descriptor), description.as_bytes())?;
    Ok(())
}

/// The extensions of the project laid out in `scratch` with the development library. The
/// library of its game is the one `built` last, or without one the installed one.
pub(super) fn lay_scene(
    project: &Path,
    scratch: &Path,
    read: &mut Inventory,
    built: Option<&Generation>,
    cancel: &AtomicBool,
) -> Result<(), StoreError> {
    let Some(built) = built else {
        return extended(project, scratch, read, (&TOOLS, Vec::new()), cancel);
    };
    placed(scratch, built, (BUILT_LIBRARY, BUILT_DESCRIPTOR, BUILT))?;
    let lines = vec!["res://frameworks_built.gdextension"];
    extended(project, scratch, read, (&BOTH, lines), cancel)
}

fn extended(
    project: &Path,
    scratch: &Path,
    read: &mut Inventory,
    (skip, mut lines): (&'static [&'static str], Vec<&str>),
    cancel: &AtomicBool,
) -> Result<(), StoreError> {
    let inputs = extensions::gather(project, cancel, skip)?;
    inputs.place(scratch)?;
    read.extensions = Some((inputs.digest(), skip));
    lines.extend(inputs.descriptors());
    development::lay_out(scratch, &lines)
}

mod buses;
mod models;
#[cfg(test)]
pub(super) mod tests;
