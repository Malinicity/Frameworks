//! The files of the user's project a preview is shown with. The preview project is apart from it,
//! so each file is copied in with what the engine made of it and what it names, by the copy a
//! tool's scratch project is made with. The user's project is only read, and nothing that holds
//! code goes in.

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

/// Copy into the preview project at `preview` the `files` of `project`, and the identities it
/// knows its files by, so that the engine loads them as the game does. Returns each file the
/// preview goes without.
pub fn preview_assets(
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
    let mut read = Inventory::default();
    let mut copy = |name: &str| {
        let named = [String::from(name)];
        scratch::loads(project, preview, &mut read, &named).map_err(io::Error::other)
    };
    copy(IDENTITIES)?;
    let known = if files.iter().any(|file| !file.uid.is_empty()) {
        project::imported(project, cancel)?
    } else {
        Vec::new()
    };
    let mut wanted = Vec::new();
    for file in files {
        // The engine takes a file by its identity, wherever it was moved to.
        let moved = known.iter().find(|asset| asset.uid == file.uid);
        let moved = moved.filter(|_| !file.uid.is_empty());
        let place = moved.map_or(file.path.as_str(), |asset| asset.path.as_str());
        // The path too, which an engine that does not know the identity goes by.
        let copied = copy(place).is_ok() && (place == file.path || copy(&file.path).is_ok());
        wanted.push((file, place, copied));
    }
    let mut coded = BTreeSet::new();
    for name in read.copied() {
        let held = preview.join(name);
        let bytes = paths::read(&held, LARGEST)?;
        if bytes.is_some_and(|bytes| code(name, &bytes)) {
            paths::remove_file(&held)?;
            coded.insert(["res://", name].concat());
        }
    }
    let mut found = Vec::new();
    for (file, place, copied) in wanted {
        let inside = place.strip_prefix("res://");
        let gap = if coded.contains(place) {
            Some(Gap::Code)
        } else if !copied {
            Some(Gap::Unread)
        } else if let Some(inside) = inside.filter(|held| preview.join(held).is_file()) {
            unimported(preview, inside)?.then_some(Gap::Unimported)
        } else {
            Some(Gap::Absent)
        };
        found.extend(gap.map(|gap| withheld(file, gap)));
    }
    Ok(found)
}

/// Whether the engine loads this file through what it made of it, and that is not there.
fn unimported(preview: &Path, name: &str) -> io::Result<bool> {
    let record = preview.join([name, ".import"].concat());
    Ok(match paths::read(&record, LARGEST)? {
        Some(record) => {
            let made = scratch::imported(&String::from_utf8_lossy(&record));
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
        // A compressed one cannot be looked into; what Godot imported holds no script.
        Some("res" | "scn") if !name.starts_with(".godot/") => {
            bytes.starts_with(b"RSCC") || holds("GDScript") || holds("CSharpScript")
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests;
