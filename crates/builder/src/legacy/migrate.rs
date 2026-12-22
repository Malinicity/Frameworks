//! Taking away what earlier versions put in a project: the plugin of the Godot editor that
//! listened for Frameworks, and the folder of tools it loaded. Only files that are exactly what
//! Frameworks wrote are touched; one the author changed is left and told.

use crate::paths;
use crate::project::Text;
use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::Path;

const FOLDER: &str = "addons/frameworks_bridge";
const PLUGIN: &str = "res://addons/frameworks_bridge/plugin.cfg";
const SETTINGS: &str = "project.godot";
const LIMIT: u64 = 1 << 20;
const CACHE: &str = ".godot/extension_list.cfg";

/// What Frameworks wrote: name, size and SHA-256 with the line ends as `\n`.
const KNOWN: [(&str, usize, &str); 5] = [
    (
        ".gdignore",
        0,
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    ),
    (
        "plugin.cfg",
        174,
        "42880b7d07460fefc3a981405d26df80521e142741fd0011afc0c393ba67eda1",
    ),
    (
        "plugin.gd",
        4143,
        "c12f05265d1ac6b162981c91f5066266c52c3b2e422eede38604a7d3bac1ed16",
    ),
    (
        "tools.gd",
        16499,
        "f197e2e01bffe33099bd93b524486d0563932ac6da8713de7e55a7b57491b78e",
    ),
    (
        "used.gd",
        5044,
        "c24c24dbaee05381885a09488b59c905ae590d548044f809de2f4f7b4af78f07",
    ),
];

/// What is there of what earlier versions made.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Legacy {
    /// The files of the plugin, by name, that are exactly what Frameworks wrote.
    pub files: Vec<&'static str>,
    /// What is in the folders of earlier versions and Frameworks did not write.
    pub others: Vec<String>,
    /// The project enables the plugin.
    pub enabled: bool,
    /// The folder of tools of an older version is there.
    pub tools: bool,
    /// The entries of the engine's list of extensions that earlier versions wrote.
    pub cache: Vec<String>,
    /// Every file that would be removed or edited, with its size and digest, so that what was
    /// shown is what is removed.
    pub inventory: Vec<(String, u64, String)>,
}

impl Legacy {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
            && self.others.is_empty()
            && !self.enabled
            && !self.tools
            && self.cache.is_empty()
    }

    /// What is there now and, unless something keeps it all in place, every file the removal
    /// would change: its path in the project, what it holds, and what it would hold, or nothing
    /// when it goes. A record of these is enough to put an interrupted removal back.
    pub fn changes(root: &Path) -> Result<(Self, Vec<Change>), String> {
        let said = |error: io::Error| error.to_string();
        let found = find(root).map_err(said)?;
        refuse(&found)?;
        let changes = planned(root, &found).map_err(said)?;
        Ok((found, changes))
    }
}

/// A file of the project, what it holds, and what it is to hold; nothing when it is removed.
type Change = (String, Vec<u8>, Option<Vec<u8>>);

fn normalized(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        if !(*byte == b'\r' && bytes.get(at + 1) == Some(&b'\n')) {
            out.push(*byte);
        }
        at += 1;
    }
    out
}

fn written(name: &str, bytes: &[u8]) -> bool {
    let same = normalized(bytes);
    KNOWN
        .iter()
        .any(|(known, size, sum)| *known == name && same.len() == *size && hex(&same) == *sum)
}

/// The list of plugins `text` enables, and where, when it names the one of Frameworks.
fn enabled(text: &str) -> Option<(Text, std::ops::Range<usize>, Vec<String>)> {
    let read = Text::read(text.to_owned()).ok()?;
    let section = read.section("editor_plugins")?;
    let span = read.span(section, "enabled")?;
    let listed: Vec<String> = read
        .at(&span)
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect();
    listed
        .iter()
        .any(|held| held == PLUGIN)
        .then_some((read, span, listed))
}

/// The most a file of the tools of an older version can be: their library is one of them.
const LIBRARY: u64 = 256 << 20;

fn held(root: &Path, path: &str) -> io::Result<Vec<u8>> {
    let limit = if path.starts_with("frameworks_tools/") {
        LIBRARY
    } else {
        LIMIT
    };
    paths::read(&root.join(path), limit)?
        .ok_or_else(|| io::Error::other(["gone while it was looked at: ", path].concat()))
}

/// The lines of the engine's list of extensions, each with its end.
fn entries(bytes: &[u8]) -> io::Result<Vec<&str>> {
    let text = std::str::from_utf8(bytes).map_err(io::Error::other)?;
    Ok(text.split_inclusive('\n').collect())
}

fn entry(line: &str) -> &str {
    line.trim_start_matches('\u{feff}')
        .trim_end_matches(['\r', '\n'])
}

/// What the project at `root` holds of what earlier versions made. What cannot be read is an
/// error, not an absence.
pub fn find(root: &Path) -> io::Result<Legacy> {
    let mut found = Legacy::default();
    if let Some(bytes) = paths::read(&root.join(SETTINGS), LIMIT)? {
        found.enabled = enabled(&String::from_utf8_lossy(&bytes)).is_some();
    }
    let folder = root.join(FOLDER);
    if paths::present(&folder)? {
        paths::ordinary(&folder, true)?;
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let ours = KNOWN.iter().find(|(known, ..)| *known == name);
            let small = entry.file_type()?.is_file() && entry.metadata()?.len() <= LIMIT;
            let read = if small {
                paths::read(&entry.path(), LIMIT)?
            } else {
                None
            };
            match (ours, read) {
                (Some((known, ..)), Some(bytes)) if written(known, &bytes) => {
                    found.files.push(known);
                }
                _ => found.others.push([FOLDER, "/", &name].concat()),
            }
        }
    }
    if let Some(tools) = crate::install::inventory(root)? {
        found.tools = tools.others.is_empty();
        found.others.extend(tools.others);
    }
    if let Some(bytes) = paths::read(&root.join(CACHE), LIMIT)? {
        let lines = entries(&bytes)?.into_iter().map(entry);
        let old = lines.filter(|line| crate::install::legacy_entry(line));
        found.cache = old.map(str::to_owned).collect();
    }
    found.files.sort_unstable();
    found.others.sort_unstable();
    if found.others.is_empty() {
        for (path, before, _) in planned(root, &found)? {
            let digest = hex(&before);
            found.inventory.push((path, before.len() as u64, digest));
        }
    }
    Ok(found)
}

/// The settings without the plugin of Frameworks: only its element leaves the list, and every
/// other byte stays as it was.
fn disabled(old: &[u8]) -> io::Result<Vec<u8>> {
    let text = std::str::from_utf8(old).map_err(io::Error::other)?;
    let (read, span, _) = enabled(text)
        .ok_or_else(|| io::Error::other("the list of plugins changed while it was read"))?;
    let quoted = ["\"", PLUGIN, "\""].concat();
    let mut value = read.at(&span).to_owned();
    while let Some((head, tail)) = value.split_once(&quoted) {
        value = if let Some(rest) = tail.trim_start().strip_prefix(',') {
            [head, rest.trim_start()].concat()
        } else if let Some(kept) = head.trim_end().strip_suffix(',') {
            [kept, tail].concat()
        } else {
            [head, tail].concat()
        };
    }
    Ok(read.edited(vec![(span, value)]).into_bytes())
}

/// The changes that take away what `found` lists, in the order they are made.
fn planned(root: &Path, found: &Legacy) -> io::Result<Vec<Change>> {
    let mut changes: Vec<Change> = Vec::new();
    if found.enabled {
        let before = held(root, SETTINGS)?;
        let after = disabled(&before)?;
        changes.push((SETTINGS.to_owned(), before, Some(after)));
    }
    for name in &found.files {
        let path = [FOLDER, "/", name].concat();
        let before = held(root, &path)?;
        // Looked at again on the very bytes that are kept and removed.
        if !written(name, &before) {
            return Err(io::Error::other(
                ["changed by someone else: ", &path].concat(),
            ));
        }
        changes.push((path, before, None));
    }
    if !found.cache.is_empty() {
        let before = held(root, CACHE)?;
        let kept: String = entries(&before)?
            .into_iter()
            .filter(|line| !found.cache.iter().any(|old| old == entry(line)))
            .collect();
        changes.push((CACHE.to_owned(), before, Some(kept.into_bytes())));
    }
    if found.tools
        && let Some(tools) = crate::install::inventory(root)?
    {
        for path in tools.files {
            let before = held(root, &path)?;
            changes.push((path, before, None));
        }
    }
    Ok(changes)
}

/// Why nothing is taken away, when there is a reason.
fn refuse(found: &Legacy) -> Result<(), String> {
    if found.others.is_empty() {
        return Ok(());
    }
    Err([
        "The folders of earlier versions hold what Frameworks did not write (",
        &found.others.join(", "),
        "). Everything was left as it is; move it out or remove the folder by hand",
    ]
    .concat())
}

/// Keep a copy of each file that is edited or removed, outside the project.
fn keep(backup: &Path, changes: &[Change]) -> io::Result<()> {
    for (path, before, _) in changes {
        let inside = match path.strip_prefix(FOLDER) {
            Some(name) => name.trim_start_matches('/'),
            None => path,
        };
        let copy = backup.join(inside);
        if let Some(folder) = copy.parent() {
            fs::create_dir_all(folder)?;
        }
        paths::new_file(&copy, before)?;
    }
    Ok(())
}

/// The folders that are left empty by the changes, the deepest first.
fn emptied(root: &Path, found: &Legacy) -> io::Result<Vec<String>> {
    let mut folders = Vec::new();
    if !found.files.is_empty() {
        folders.push(FOLDER.to_owned());
    }
    if found.tools
        && let Some(tools) = crate::install::inventory(root)?
    {
        folders.extend(tools.folders);
    }
    Ok(folders)
}

/// Take away the plugin, its place in the settings, the folder of tools and their entries in the
/// engine's list, keeping a copy of what is removed in `backup`, which must be outside the
/// project. Whatever fails puts back what was taken. Returns what was done, one line each;
/// nothing to do is not an error.
pub fn remove(root: &Path, backup: &Path) -> Result<Vec<String>, String> {
    remove_with(root, backup, |_| Ok(()))
}

/// `remove`, with `before` called ahead of each change.
fn remove_with(
    root: &Path,
    backup: &Path,
    mut before: impl FnMut(&str) -> io::Result<()>,
) -> Result<Vec<String>, String> {
    let said = |error: io::Error| error.to_string();
    let (found, changes) = Legacy::changes(root)?;
    if found.is_empty() {
        return Ok(Vec::new());
    }
    if backup.starts_with(root) {
        return Err(String::from("The copy must be kept outside the project"));
    }
    fs::create_dir_all(backup).map_err(said)?;
    if fs::read_dir(backup).map_err(said)?.next().is_some() {
        return Err(String::from("The place for the copy is not empty"));
    }
    keep(backup, &changes).map_err(said)?;
    let folders = emptied(root, &found).map_err(said)?;
    let mut applied = 0;
    let ran = (|| -> io::Result<()> {
        for (path, old, new) in &changes {
            before(path)?;
            paths::replace(&root.join(path), root, Some(old), new.as_deref())?;
            applied += 1;
        }
        for folder in &folders {
            fs::remove_dir(root.join(folder))?;
        }
        Ok(())
    })();
    if let Err(error) = ran {
        let left = put_back(root, changes.iter().take(applied));
        let mut text = error.to_string();
        if !left.is_empty() {
            text.push_str(&["; left as they are now: ", &left.join(", ")].concat());
            text.push_str(&[". Copies are in ", &backup.to_string_lossy()].concat());
        }
        return Err(text);
    }
    let mut done = Vec::new();
    if found.enabled {
        done.push("The plugin is no longer enabled in project.godot");
    }
    if !found.files.is_empty() {
        done.push("addons/frameworks_bridge was removed");
    }
    if found.tools {
        done.push("frameworks_tools was removed");
    }
    if !found.cache.is_empty() {
        done.push("The engine's list of extensions no longer names the old libraries");
    }
    Ok(done.into_iter().map(str::to_owned).collect())
}

/// Put back the changes that were made, last first, each only when the file holds what the
/// removal left there. The paths of the others are returned.
fn put_back<'a>(root: &Path, made: impl Iterator<Item = &'a Change>) -> Vec<String> {
    let mut left = Vec::new();
    for (path, old, new) in made.collect::<Vec<_>>().into_iter().rev() {
        let place = root.join(path);
        let back = || -> io::Result<()> {
            if let Some(folder) = place.parent() {
                fs::create_dir_all(folder)?;
            }
            if paths::read(&place, LIBRARY)?.as_deref() == Some(old.as_slice()) {
                return Ok(());
            }
            paths::replace(&place, root, new.as_deref(), Some(old))
        };
        if back().is_err() {
            left.push(path.clone());
        }
    }
    left
}

#[cfg(test)]
mod tests;

fn digit(nibble: u8) -> char {
    let base = if nibble < 10 { b'0' } else { b'a' - 10 };
    char::from(base + nibble)
}

/// The SHA-256 of `data` as lowercase hexadecimal.
fn hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let nibbles = digest.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    nibbles.map(digit).collect()
}
