//! The files a tool asks to move: what moves with each, who names them, and whether each row may
//! still be done. Nothing here moves a file; it settles what would move and what stops it.

use crate::paths;
use crate::project::project_files;
use compiler::Fnv;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// The sidecars the engine keeps beside a file, and the file itself first.
const BESIDE: [&str; 3] = ["", ".import", ".uid"];
/// Folders that are Frameworks' own.
const OWN: [&str; 2] = ["frameworks_generated", "frameworks_tools"];
/// Files that can name another by its path or its unique id.
const NAMING: [&str; 15] = [
    "cfg",
    "fwdoc",
    "gdextension",
    "gdshader",
    "gdshaderinc",
    "gltf",
    "godot",
    "json",
    "mtl",
    "obj",
    "res",
    "scn",
    "tres",
    "tscn",
    "import",
];
const BINARY: [&str; 2] = ["res", "scn"];
/// The most of a file that is read to look for what names a moved one.
const LARGEST: u64 = 64 << 20;
const DOCK: &str = ". Move it in the FileSystem dock of Godot, which updates what refers to it";

/// One file that moves, by its names inside the project, and what it held when it was seen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Row {
    pub from: String,
    pub to: String,
    pub size: u64,
    pub sum: u64,
}

impl Row {
    /// The same row done the other way.
    pub fn reversed(&self) -> Self {
        Self {
            from: self.to.clone(),
            to: self.from.clone(),
            size: self.size,
            sum: self.sum,
        }
    }
}

/// `res://a/b` as `a/b`, when that names a file the project may give away or take: an ordinary,
/// simple name below the root, outside the folders and the hidden files of the engine.
fn inside(name: &str) -> Result<String, String> {
    let refuse = || ["Not a file of the project: ", name].concat();
    let relative = name.strip_prefix("res://").ok_or_else(refuse)?;
    if relative.is_empty() || relative.contains(['\\', ':']) {
        return Err(refuse());
    }
    for part in relative.split('/') {
        let lower = part.to_ascii_lowercase();
        if part.is_empty() || part == "." || part == ".." || part.starts_with('.') {
            return Err(refuse());
        }
        if OWN.contains(&lower.as_str()) {
            return Err(refuse());
        }
    }
    paths::plain(Path::new(relative)).map_err(|_| refuse())?;
    Ok(relative.to_owned())
}

fn full(root: &Path, relative: &str) -> PathBuf {
    root.join(relative)
}

/// Whether every folder above `relative` is an ordinary one and, when `leaf` says what it is, so is
/// it: `Some(true)` a folder, `Some(false)` a file.
fn ordinary(root: &Path, relative: &str, leaf: Option<bool>) -> bool {
    let mut at = root.to_path_buf();
    let parts: Vec<&str> = relative.split('/').collect();
    for (index, part) in parts.iter().enumerate() {
        at.push(part);
        let last = index + 1 == parts.len();
        let kind = if last { leaf } else { Some(true) };
        let Some(directory) = kind else {
            return true;
        };
        if paths::ordinary(&at, directory).is_err() {
            return false;
        }
    }
    true
}

/// The file at `path` is held by one name only: a hard link would be moved from under its twin.
fn single(path: &Path) -> bool {
    #[cfg(windows)]
    {
        let held = fs::File::open(path)
            .and_then(|file| winapi_util::file::information(&file))
            .map(|info| info.number_of_links());
        matches!(held, Ok(1))
    }
    #[cfg(not(windows))]
    {
        fs::metadata(path).is_ok()
    }
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let held = paths::read(path, LARGEST).map_err(|error| error.to_string())?;
    held.ok_or_else(|| ["Not read, so nothing moves: ", &path.to_string_lossy()].concat())
}

fn sum_of(bytes: &[u8]) -> u64 {
    let mut sum = Fnv::new();
    sum.feed(bytes);
    sum.finish()
}

fn key(relative: &str) -> String {
    relative.to_ascii_lowercase()
}

/// Every file `pairs` move, the sidecars beside each included, with what each holds now. The plan
/// is refused whole when one of its files cannot move, when two would meet, or when another file
/// of the project names one of them.
pub fn expand(
    root: &Path,
    pairs: &[(String, String)],
    cancel: &AtomicBool,
) -> Result<Vec<Row>, String> {
    let mut rows: Vec<Row> = Vec::new();
    let mut primaries = Vec::new();
    for (from, to) in pairs {
        let (from, to) = (inside(from)?, inside(to)?);
        for name in [&from, &to] {
            let lower = key(name);
            if lower.ends_with(".uid") || lower.ends_with(".import") {
                return Err(["Move the primary resource, not its sidecar: ", name].concat());
            }
        }
        if rows.iter().any(|row| key(&row.from) == key(&from)) {
            return Err(["The plan moves ", &from, " twice"].concat());
        }
        if rows.iter().any(|row| key(&row.to) == key(&to)) || key(&from) == key(&to) {
            return Err(["Two files would be called, or only the case differs: ", &to].concat());
        }
        if !full(root, &from).is_file() || !ordinary(root, &from, Some(false)) {
            return Err(["The project has no file ", &from].concat());
        }
        let folder = to.rsplit_once('/').map_or("", |(folder, _)| folder);
        if !folder.is_empty()
            && (!full(root, folder).is_dir() || !ordinary(root, folder, Some(true)))
        {
            return Err(["The project has no folder ", folder].concat());
        }
        relocation(root, &from, &to)?;
        for end in BESIDE {
            let (a, b) = ([&from, end].concat(), [&to, end].concat());
            let present = |name: &str| paths::present(&full(root, name)).map_err(|e| e.to_string());
            if !present(&a)? {
                if present(&b)? {
                    return Err(["There is already ", &b].concat());
                }
                continue;
            }
            if present(&b)? {
                return Err(["There is already ", &b].concat());
            }
            let path = full(root, &a);
            if !ordinary(root, &a, Some(false)) || !single(&path) {
                return Err(["Not a file Frameworks can move: ", &a].concat());
            }
            let bytes = read(&path)?;
            rows.push(Row {
                from: a,
                to: b,
                size: bytes.len() as u64,
                sum: sum_of(&bytes),
            });
        }
        primaries.push((from, to));
    }
    for row in &rows {
        if rows.iter().any(|other| key(&other.to) == key(&row.from)) {
            return Err(["Overlapping source and destination: ", &row.from].concat());
        }
    }
    holding(root, &primaries, cancel)?;
    Ok(rows)
}

/// Whether `row` may be done now: the file is the one that was seen and the destination is free.
pub fn ready(root: &Path, row: &Row) -> Result<(), String> {
    let (from, to) = (full(root, &row.from), full(root, &row.to));
    let said = || {
        [
            "File changed or destination occupied: ",
            &row.from,
            " → ",
            &row.to,
        ]
        .concat()
    };
    if !ordinary(root, &row.from, Some(false)) || !ordinary(root, &row.to, None) || !single(&from) {
        return Err(said());
    }
    if paths::present(&to).map_err(|error| error.to_string())? {
        return Err(said());
    }
    let parent = to.parent().ok_or_else(said)?;
    paths::ordinary(parent, true).map_err(|_| said())?;
    let bytes = read(&from)?;
    if bytes.len() as u64 != row.size || sum_of(&bytes) != row.sum {
        return Err(["File changed since the plan: ", &row.from].concat());
    }
    Ok(())
}

/// What a file of each kind names, by a path written from its own folder.
fn written(extension: &str, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let quoted = |line: &str, marker: &str| -> Option<String> {
        let after = line.split_once(marker)?.1;
        Some(after.split('"').next()?.to_owned())
    };
    for line in text.lines() {
        let path = match extension {
            "tscn" | "tres" if line.trim_start().starts_with("[ext_resource") => {
                quoted(line, "path=\"")
            }
            "gdshader" | "gdshaderinc" if line.trim_start().starts_with("#include") => {
                quoted(line, "\"")
            }
            "gltf" => quoted(line, "\"uri\"").and_then(|_| {
                let after = line.split_once("\"uri\"")?.1;
                let (_, rest) = after.split_once('"')?;
                Some(rest.split('"').next()?.to_owned())
            }),
            "obj" if line.trim_start().starts_with("mtllib") => {
                Some(line.trim_start()["mtllib".len()..].trim().to_owned())
            }
            "mtl" => {
                let word = line.split_whitespace().next().map_or("", str::trim);
                let texture = word.starts_with("map_")
                    || matches!(word, "bump" | "disp" | "decal" | "refl" | "norm");
                texture.then(|| match line.split_whitespace().last() {
                    Some(held) => held.to_owned(),
                    None => String::new(),
                })
            }
            _ => None,
        };
        if let Some(path) = path.filter(|held| !held.is_empty()) {
            let path = if extension == "gltf" {
                uri_decoded(&path)
            } else {
                path
            };
            if !path.contains("://") && !path.starts_with('/') && !path.starts_with("data:") {
                found.push(path);
            }
        }
    }
    found
}

fn uri_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let code = bytes
            .get(at + 1..at + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (*byte, code) {
            (b'%', Some(code)) => {
                out.push(code);
                at += 3;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `base/path` without `.` and `..`, or nothing when it climbs out of the project.
fn joined(base: &str, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = if base.is_empty() {
        Vec::new()
    } else {
        base.split('/').collect()
    };
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            held => parts.push(held),
        }
    }
    Some(parts.join("/"))
}

fn folder_of(relative: &str) -> &str {
    relative.rsplit_once('/').map_or("", |(folder, _)| folder)
}

fn extension_of(relative: &str) -> String {
    let name = relative.rsplit('/').next().map_or("", str::trim);
    name.rsplit_once('.')
        .map_or_else(String::new, |(_, held)| held.to_ascii_lowercase())
}

/// The relative paths a file writes must still mean the same thing after it moves.
fn relocation(root: &Path, from: &str, to: &str) -> Result<(), String> {
    let extension = extension_of(from);
    let (before, after) = (folder_of(from), folder_of(to));
    if before == after || BINARY.contains(&extension.as_str()) {
        return Ok(());
    }
    let bytes = read(&full(root, from))?;
    let text = String::from_utf8_lossy(&bytes);
    for path in written(&extension, &text) {
        if joined(before, &path) != joined(after, &path) {
            return Err([from, " has a relative reference to ", &path, DOCK].concat());
        }
    }
    Ok(())
}

/// The unique id a file has, as the engine writes it beside the file.
fn unique_id(root: &Path, relative: &str) -> Option<String> {
    for end in [".uid", ".import"] {
        let bytes = read(&full(root, &[relative, end].concat())).ok()?;
        let text = String::from_utf8_lossy(&bytes);
        let found = text.split("uid://").nth(1)?;
        let id: String = found
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();
        if !id.is_empty() {
            return Some(["uid://", &id].concat());
        }
    }
    None
}

/// Why the files cannot move, or nothing when no other file of the project names them, by path or
/// by unique id. A path a program puts together as it runs cannot be seen: that is the limit of
/// this look, and what the author is told to check.
fn holding(root: &Path, primaries: &[(String, String)], cancel: &AtomicBool) -> Result<(), String> {
    let mut wanted: Vec<(String, Vec<String>)> = Vec::new();
    for (from, _) in primaries {
        let mut names = vec![["res://", from].concat()];
        names.extend(unique_id(root, from));
        wanted.push((from.clone(), names));
    }
    let files = project_files(root, &NAMING, cancel).map_err(|error| error.to_string())?;
    for path in files {
        let relative = path
            .strip_prefix(root)
            .map_err(|_| String::from("A file outside the project"))?
            .to_string_lossy()
            .replace('\\', "/");
        if primaries
            .iter()
            .any(|(from, _)| BESIDE.iter().any(|end| [from, *end].concat() == relative))
        {
            continue;
        }
        let bytes = read(&path)?;
        let extension = extension_of(&relative);
        let binary = BINARY.contains(&extension.as_str());
        if binary && !bytes.starts_with(b"RSRC") && !bytes.starts_with(b"RSCC") {
            return Err(["Not read, so nothing moves: res://", &relative].concat());
        }
        let text = String::from_utf8_lossy(&bytes);
        // A document of a tool names files to move them, and uses none.
        if extension == "fwdoc" && text.replace('\r', "").contains("\ntool\n") {
            continue;
        }
        let relatives = if binary {
            Vec::new()
        } else {
            written(&extension, &text)
        };
        for (from, names) in &wanted {
            let direct = names.iter().any(|name| {
                if binary {
                    bytes
                        .windows(name.len())
                        .any(|window| window == name.as_bytes())
                } else {
                    text.contains(name.as_str())
                }
            });
            let by_path = relatives
                .iter()
                .any(|path| joined(folder_of(&relative), path).as_deref() == Some(from.as_str()));
            if direct || by_path {
                return Err(["res://", &relative, " refers to res://", from, DOCK].concat());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
