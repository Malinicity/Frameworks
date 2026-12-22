//! The temporary project a tool runs in: the library of the tools, the extensions of the project
//! that the tool needs, and a copy of the scene it looks at with what that scene names. The
//! project itself is only read.

use crate::catalog::extensions;
use crate::development;
use crate::paths;
use crate::store::{Generation, StoreError};
use compiler::Fnv;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

const LIBRARY: &str = "frameworks_tools.dll";
const DESCRIPTOR: &str = "frameworks_tools.gdextension";
const DESCRIPTION: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = \"4.8\"\nreloadable = false\n\n[libraries]\nwindows.debug.x86_64 = \"res://frameworks_tools.dll\"\nwindows.release.x86_64 = \"res://frameworks_tools.dll\"\n";
/// The most that is copied for one run.
const FILES: usize = 4096;
const BYTES: u64 = 512 << 20;
/// What the descriptors of the game's own library are called: the tools' library holds the same
/// classes, so the game's is not loaded beside it.
const GAME: [&str; 2] = [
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

/// What the copy holds: the files that may change, and how many bytes there are.
#[derive(Default)]
pub(super) struct Copied {
    pub files: BTreeSet<String>,
    bytes: u64,
}

impl Copied {
    fn copy(
        &mut self,
        project: &Path,
        scratch: &Path,
        relative: &str,
    ) -> Result<Vec<u8>, StoreError> {
        let source = project.join(relative);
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
        self.files.insert(relative.to_owned());
        Ok(bytes)
    }
}

/// What a scene or a resource of text names, as `a/b` inside the project.
fn named(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in text
        .lines()
        .filter(|line| line.trim_start().starts_with("[ext_resource"))
    {
        if let Some(after) = line.split_once("path=\"")
            && let Some(path) = after.1.split('"').next()
            && let Some(inside) = path.strip_prefix("res://")
        {
            found.push(inside.to_owned());
        }
    }
    found
}

/// The files the engine made of an imported one, which the `.import` record names.
fn imported(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for part in text.split('"').skip(1).step_by(2) {
        if let Some(inside) = part.strip_prefix("res://.godot/") {
            found.push([".godot/", inside].concat());
        }
    }
    found
}

/// Copy the scene and what it names, however deep, with the sidecars of each.
pub(super) fn scene(project: &Path, scratch: &Path, scene: &str) -> Result<Copied, StoreError> {
    let mut copied = Copied::default();
    let mut waiting = vec![relative(scene)?];
    let mut seen = BTreeSet::new();
    while let Some(next) = waiting.pop() {
        if !seen.insert(next.clone()) {
            continue;
        }
        let bytes = copied.copy(project, scratch, &next)?;
        let text = next.ends_with(".tscn") || next.ends_with(".tres");
        if text {
            waiting.extend(named(&String::from_utf8_lossy(&bytes)));
        }
        let record = [&next, ".import"].concat();
        if paths::present(&project.join(&record))? {
            let held = copied.copy(project, scratch, &record)?;
            for made in imported(&String::from_utf8_lossy(&held)) {
                if paths::present(&project.join(&made))? {
                    copied.copy(project, scratch, &made)?;
                }
            }
        }
        let unique = [&next, ".uid"].concat();
        if paths::present(&project.join(&unique))? {
            copied.copy(project, scratch, &unique)?;
        }
    }
    Ok(copied)
}

/// The library of the tools, verified against what was published, and the extensions of the
/// project, laid out in `scratch` with the development library.
pub(super) fn lay(
    project: &Path,
    scratch: &Path,
    generation: &Generation,
    cancel: &AtomicBool,
) -> Result<(), StoreError> {
    generation.verify()?;
    let bytes = fs::read(generation.library())?;
    let held = &generation.manifest().library;
    let mut sum = Fnv::new();
    sum.feed(&bytes);
    if (bytes.len() as u64, sum.finish()) != (held.size, held.sum) {
        return Err(StoreError::Refused(
            "the library of the tools changed while it was read",
        ));
    }
    paths::new_file(&scratch.join(LIBRARY), &bytes)?;
    paths::new_file(&scratch.join(DESCRIPTOR), DESCRIPTION.as_bytes())?;
    let inputs = extensions::gather(project, cancel, &GAME)?;
    inputs.place(scratch)?;
    let mut lines = vec!["res://frameworks_tools.gdextension"];
    lines.extend(inputs.descriptors());
    development::lay_out(scratch, &lines)
}
