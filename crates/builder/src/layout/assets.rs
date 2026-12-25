//! The files of the user's project a preview is shown with. The preview project is apart from it,
//! so each file is copied in with what the engine made of it and what it names, by the copy a
//! tool's scratch project is made with. The user's project is only read, and nothing that holds
//! code goes in. What a binary resource uses is asked of the engine.

use super::depends::dependencies;
use crate::paths;
use crate::project::{self, SOURCES};
use crate::resource_tools::scratch::{self, Inventory};
use std::collections::BTreeSet;
use std::fmt;
use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// The identities the engine knows the files of the project by.
const IDENTITIES: &str = "res://.godot/uid_cache.bin";
const LARGEST: u64 = 512 << 20;
/// How a binary resource of the engine starts, and a compressed one.
const BINARY: &[u8] = b"RSRC";
const COMPRESSED: &[u8] = b"RSCC";

/// A file a class is shown with, as the document names it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreviewFile {
    /// What the engine calls it, or nothing.
    pub uid: String,
    pub path: String,
}

/// Why a preview is shown without a file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gap {
    Absent,
    /// Godot has made nothing of it yet.
    Unimported,
    /// Loading it could run a script.
    Code,
    /// It, or a file it names, cannot be copied.
    Unread,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Withheld {
    pub path: String,
    pub gap: Gap,
}

impl fmt::Display for Withheld {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Not in the preview: ")?;
        f.write_str(&self.path)?;
        f.write_str(match self.gap {
            Gap::Absent => " · the project has no such file",
            Gap::Unimported => " · Godot has not imported it: run the game once",
            Gap::Code => " · it holds code, which a preview does not run",
            Gap::Unread => " · it, or a file it uses, cannot be read",
        })
    }
}

/// Give each file named by its identity alone, as a setting names one, the path the engine
/// knows it by.
fn resolve(
    engine: &Path,
    preview: &Path,
    files: &mut [PreviewFile],
    cancel: &AtomicBool,
) -> io::Result<()> {
    let alone = files.iter().filter(|held| held.path.starts_with("uid://"));
    let alone: Vec<String> = alone.map(|held| held.path.clone()).collect();
    if alone.is_empty() {
        return Ok(());
    }
    let told = dependencies(engine, preview, &alone, cancel)?;
    for file in files {
        if let Some(found) = told.iter().find(|held| held.uid == file.path) {
            file.clone_from(found);
        }
    }
    Ok(())
}

/// Take out of the preview each newly copied file that holds code. Returns the binary resources
/// among the new ones that stay.
fn sift(
    preview: &Path,
    read: &Inventory,
    sifted: &mut BTreeSet<String>,
    coded: &mut BTreeSet<String>,
) -> io::Result<Vec<String>> {
    let mut binary = Vec::new();
    for name in read.copied() {
        if !sifted.insert(name.to_owned()) {
            continue;
        }
        let held = preview.join(name);
        let Some(bytes) = paths::read(&held, LARGEST)? else {
            continue;
        };
        if code(name, &bytes) {
            paths::remove_file(&held)?;
            coded.insert(["res://", name].concat());
        } else if !name.starts_with(".godot/") && bytes.starts_with(BINARY) {
            binary.push(["res://", name].concat());
        }
    }
    Ok(binary)
}

/// Copy into the preview project at `preview` the `files` of `project`, what those use, and the
/// identities it knows its files by, so that the engine loads them as the game does. Returns
/// each file the preview goes without.
///
/// `preview` has the development library installed: `engine` is run on it to say what a binary
/// resource uses, so this is for a worker thread.
pub fn preview_assets(
    engine: &Path,
    project: Option<&Path>,
    preview: &Path,
    files: &[PreviewFile],
    cancel: &AtomicBool,
) -> io::Result<Vec<Withheld>> {
    let withheld = |file: &PreviewFile, gap| Withheld {
        path: file.path.clone(),
        gap,
    };
    let Some(project) = project.filter(|_| !files.is_empty()) else {
        let absent = files.iter().map(|file| withheld(file, Gap::Absent));
        return Ok(absent.collect());
    };
    let copy = |read: &mut Inventory, name: &str| {
        let named = [String::from(name)];
        scratch::loads(project, preview, read, &named).map_err(io::Error::other)
    };
    let mut read = Inventory::default();
    copy(&mut read, IDENTITIES)?;
    let (mut sifted, mut coded) = (BTreeSet::new(), BTreeSet::new());
    let mut waiting = files.to_vec();
    // Nothing with code is there when the engine is first run.
    sift(preview, &read, &mut sifted, &mut coded)?;
    resolve(engine, preview, &mut waiting, cancel)?;
    let mut known = None;
    let mut wanted: Vec<(PreviewFile, String, bool)> = Vec::new();
    while !waiting.is_empty() {
        if known.is_none() && waiting.iter().any(|file| !file.uid.is_empty()) {
            known = Some(project::imported(project, cancel)?);
        }
        for file in std::mem::take(&mut waiting) {
            if wanted.iter().any(|(held, ..)| held.path == file.path) {
                continue;
            }
            // The engine takes a file by its identity, wherever it was moved to.
            let mut assets = known.iter().flatten();
            let moved = assets.find(|asset| !file.uid.is_empty() && asset.uid == file.uid);
            let place = moved.map_or_else(|| file.path.clone(), |asset| asset.path.clone());
            // The path too, which an engine that does not know the identity goes by.
            let copied = copy(&mut read, &place).is_ok()
                && (place == file.path || copy(&mut read, &file.path).is_ok());
            wanted.push((file, place, copied));
        }
        let binary = sift(preview, &read, &mut sifted, &mut coded)?;
        if !binary.is_empty() {
            waiting = dependencies(engine, preview, &binary, cancel)?;
        }
    }
    let mut found = Vec::new();
    for (file, place, copied) in wanted {
        let inside = place.strip_prefix("res://");
        let gap = if coded.contains(&place) {
            Some(Gap::Code)
        } else if !copied {
            Some(Gap::Unread)
        } else if let Some(inside) = inside.filter(|held| preview.join(held).is_file()) {
            unimported(preview, inside)?.then_some(Gap::Unimported)
        } else {
            Some(Gap::Absent)
        };
        found.extend(gap.map(|gap| withheld(&file, gap)));
    }
    Ok(found)
}

/// Whether the engine loads this file through what it made of it, and that is not there.
fn unimported(preview: &Path, name: &str) -> io::Result<bool> {
    let record = preview.join([name, ".import"].concat());
    Ok(match paths::read(&record, LARGEST)? {
        Some(record) => {
            let made = scratch::imported(&String::from_utf8_lossy(&record));
            let made = made.map_err(io::Error::other)?;
            !made.iter().any(|held| preview.join(held).is_file())
        }
        None => ending(name).is_some_and(|end| SOURCES.contains(&end.as_str())),
    })
}

fn ending(name: &str) -> Option<String> {
    let end = name.rsplit_once('.').map(|(_, end)| end);
    end.map(str::to_ascii_lowercase)
}

/// Whether the engine could run something in loading this file.
fn code(name: &str, bytes: &[u8]) -> bool {
    let holds = |word: &str| {
        let mut parts = bytes.windows(word.len());
        parts.any(|part| part == word.as_bytes())
    };
    match ending(name).as_deref() {
        Some("gd" | "gdc" | "cs" | "gdextension" | "dll") => true,
        Some("tres" | "tscn") => ["GDScript", "CSharpScript", "Script"]
            .iter()
            .any(|class| holds(&["type=\"", class, "\""].concat())),
        // What Godot imported holds no script.
        _ if name.starts_with(".godot/") => false,
        // A compressed one cannot be looked into; a binary one may have any ending.
        end => {
            let resource = matches!(end, Some("res" | "scn")) || bytes.starts_with(BINARY);
            bytes.starts_with(COMPRESSED)
                || (resource && (holds("GDScript") || holds("CSharpScript")))
        }
    }
}

#[cfg(test)]
mod tests;
