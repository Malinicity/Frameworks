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
const TOOLS: &str = "res://frameworks_tools/";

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
    /// Files in its folder that are not.
    pub others: Vec<String>,
    /// The project enables the plugin.
    pub enabled: bool,
    /// The folder of tools of an older version is there.
    pub tools: bool,
}

impl Legacy {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.others.is_empty() && !self.enabled && !self.tools
    }
}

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

/// What the project at `root` holds of what earlier versions made.
pub fn find(root: &Path) -> io::Result<Legacy> {
    let mut found = Legacy {
        tools: matches!(crate::has_legacy_tools(root), Ok(true)),
        ..Legacy::default()
    };
    if let Some(bytes) = paths::read(&root.join(SETTINGS), LIMIT)? {
        found.enabled = enabled(&String::from_utf8_lossy(&bytes)).is_some();
    }
    let folder = root.join(FOLDER);
    if !paths::present(&folder)? {
        return Ok(found);
    }
    paths::ordinary(&folder, true)?;
    for entry in fs::read_dir(&folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let ours = KNOWN.iter().find(|(known, ..)| *known == name);
        let read = paths::read(&entry.path(), LIMIT).ok().flatten();
        match (ours, read) {
            (Some((known, ..)), Some(bytes)) if written(known, &bytes) => found.files.push(known),
            _ => found.others.push(name),
        }
    }
    found.files.sort_unstable();
    found.others.sort_unstable();
    Ok(found)
}

/// Why the plugin cannot be taken away, when there is a reason.
fn refuse(found: &Legacy) -> Result<(), String> {
    if found.others.is_empty() {
        return Ok(());
    }
    Err([
        "addons/frameworks_bridge holds what Frameworks did not write (",
        &found.others.join(", "),
        "). It was left as it is; remove it by hand",
    ]
    .concat())
}

/// The settings as they were and the files taken from the plugin.
type Held<'a> = (&'a Option<Vec<u8>>, &'a [(&'static str, Vec<u8>)]);

/// Keep a copy of `bytes` in `backup` under `name`.
fn keep(backup: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    paths::new_file(&backup.join(name), bytes)
}

/// Take away the plugin, its place in the settings and the folder of tools, keeping a copy of
/// what is removed in `backup`, which must be outside the project. Whatever fails puts back what
/// was taken. Returns what was done, one line each; nothing to do is not an error.
pub fn remove(root: &Path, backup: &Path) -> Result<Vec<String>, String> {
    let said = |error: io::Error| error.to_string();
    let found = find(root).map_err(said)?;
    refuse(&found)?;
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
    let settings = root.join(SETTINGS);
    let before = paths::read(&settings, LIMIT).map_err(said)?;
    let mut done = Vec::new();
    let mut taken: Vec<(&str, Vec<u8>)> = Vec::new();
    let ran = (|| -> io::Result<()> {
        let folder = root.join(FOLDER);
        for name in &found.files {
            let path = folder.join(name);
            let Some(bytes) = paths::read(&path, LIMIT)? else {
                continue;
            };
            keep(backup, name, &bytes)?;
            taken.push((name, bytes));
        }
        if found.enabled
            && let Some(old) = &before
        {
            keep(backup, SETTINGS, old)?;
            let text = String::from_utf8_lossy(old);
            if let Some((read, span, listed)) = enabled(&text) {
                let rest: Vec<String> = listed.into_iter().filter(|held| held != PLUGIN).collect();
                let quoted: Vec<String> = rest
                    .iter()
                    .map(|held| ["\"", held, "\""].concat())
                    .collect();
                let value = ["PackedStringArray(", &quoted.join(", "), ")"].concat();
                let new = read.edited(vec![(span, value)]);
                paths::replace(&settings, root, Some(old), Some(new.as_bytes()))?;
                done.push(String::from(
                    "The plugin is no longer enabled in project.godot",
                ));
            }
        }
        for (name, bytes) in &taken {
            paths::replace(&folder.join(name), root, Some(bytes), None)?;
        }
        if !taken.is_empty() {
            fs::remove_dir(&folder)?;
            done.push(String::from("addons/frameworks_bridge was removed"));
        }
        if found.tools {
            forget_tools(root)?;
            done.push(String::from("frameworks_tools was removed"));
        }
        Ok(())
    })();
    match ran {
        Ok(()) => Ok(done),
        Err(error) => {
            let back = put_back(root, (&before, &taken), found.enabled);
            let text = [
                error.to_string(),
                back.err().map_or_else(String::new, |why| {
                    [
                        "; and putting back failed: ",
                        &why.to_string(),
                        ". Copies are in ",
                        &backup.to_string_lossy(),
                    ]
                    .concat()
                }),
            ]
            .concat();
            Err(text)
        }
    }
}

fn put_back(root: &Path, (settings, taken): Held<'_>, edited: bool) -> io::Result<()> {
    let folder = root.join(FOLDER);
    if !taken.is_empty() {
        match fs::create_dir(&folder) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    for (name, bytes) in taken {
        if !paths::present(&folder.join(name))? {
            paths::new_file(&folder.join(name), bytes)?;
        }
    }
    if edited && let Some(old) = settings {
        let path = root.join(SETTINGS);
        let now = paths::read(&path, LIMIT)?;
        if now.as_deref() != Some(old.as_slice()) {
            paths::replace(&path, root, now.as_deref(), Some(old))?;
        }
    }
    Ok(())
}

/// The tools an older version put in the project, and the place the engine's cache keeps for them.
fn forget_tools(root: &Path) -> io::Result<()> {
    let cache = root.join(CACHE);
    if let Some(bytes) = paths::read(&cache, LIMIT)? {
        let text = String::from_utf8_lossy(&bytes);
        let kept: Vec<&str> = text
            .lines()
            .filter(|line| !line.starts_with(TOOLS))
            .collect();
        if kept.len() != text.lines().count() {
            let mut new = kept.join("\n");
            if !new.is_empty() {
                new.push('\n');
            }
            paths::replace(&cache, root, Some(&bytes), Some(new.as_bytes()))?;
        }
    }
    crate::remove_legacy_tools(root)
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
