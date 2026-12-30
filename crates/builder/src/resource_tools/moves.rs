//! The files a tool asks to move: what moves with each, who names them, and whether each row may
//! still be done. Nothing here moves a file; it settles what would move and what stops it.

mod refs;
mod removal;
mod rewrite;
mod users;
mod written;

pub(super) use refs::{folder_of, resolved};
pub use removal::{
    Doomed, Kept, Referencer, Removal, Unused, Used, asset_removal, remove_assets, unused_assets,
};
pub(super) use written::external;

use super::Replace;
use super::others::untouched;
use crate::paths;
use crate::project::LARGEST_SCENE;
use compiler::Fnv;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// The sidecars the engine keeps beside a file, and the file itself first.
const BESIDE: [&str; 3] = ["", ".import", ".uid"];
/// Folders that are Frameworks' own.
const OWN: [&str; 2] = ["frameworks_generated", "frameworks_tools"];
/// The manifests and documents, which are managed in the editor.
const AUTHORED: [&str; 2] = ["fwks", "fwdoc"];
/// The most of a file that is read to look for what names a moved one, unless it is a scene or
/// a resource of text.
const LARGEST: u64 = 64 << 20;
/// What a tool may move: resources and the files assets are made of. Code, the files of the
/// engine and everything else stay, whatever the case they are written in.
const ADMITTED: [&str; 47] = [
    "anim",
    "bin",
    "blend",
    "bmp",
    "csv",
    "dae",
    "dds",
    "exr",
    "fbx",
    "fnt",
    "font",
    "gdshader",
    "gdshaderinc",
    "glb",
    "gltf",
    "hdr",
    "jpeg",
    "jpg",
    "json",
    "ktx",
    "ktx2",
    "lmbake",
    "material",
    "mesh",
    "meshlib",
    "mp3",
    "mtl",
    "multimesh",
    "obj",
    "ogg",
    "ogv",
    "otf",
    "png",
    "res",
    "scn",
    "stylebox",
    "svg",
    "tga",
    "theme",
    "tres",
    "tscn",
    "ttf",
    "txt",
    "wav",
    "webp",
    "woff",
    "woff2",
];

/// The dependencies the engine listed for a binary container, by its name inside the project. One
/// that is not here could not be determined.
pub(super) type Known = BTreeMap<String, Vec<String>>;

/// One file that moves, by its names inside the project, and what it held when it was seen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Row {
    pub from: String,
    pub to: String,
    pub size: u64,
    pub sum: u64,
}

impl Row {
    /// The rows of a plan that also writes the `rewritten` files, asked again before it is applied:
    /// refused as [`expand`] is, except that what those files say of a moved file is taken to be
    /// written anew.
    pub fn planned(
        root: &Path,
        pairs: &[(String, String)],
        rewritten: &[String],
        cancel: &AtomicBool,
    ) -> Result<Vec<Self>, String> {
        let may = |name: &str| rewritten.iter().any(|held| held == name);
        plan(root, pairs, &Known::new(), &mut Vec::new(), &may, cancel)
    }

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
    let text = path
        .extension()
        .is_some_and(|held| held.eq_ignore_ascii_case("tscn") || held.eq_ignore_ascii_case("tres"));
    let most = if text { LARGEST_SCENE } else { LARGEST };
    let held = paths::read(path, most).map_err(|error| error.to_string())?;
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

/// Whether a tool may give a file the name `from` had the name `to`: neither is one the editor
/// manages. A new plan is asked this; putting an earlier change back is not.
fn unmanaged(from: &str, to: &str) -> Result<(), String> {
    for name in [from, to] {
        if AUTHORED.contains(&refs::extension_of(name).as_str()) {
            return Err([
                "Manifests and documents are managed in the editor: res://",
                name,
            ]
            .concat());
        }
    }
    Ok(())
}

/// Every file `pairs` move, the sidecars beside each included, with what each holds now. The plan
/// is refused whole when one of its files cannot move, when two would meet, or when another file
/// of the project names one of them.
pub fn expand(
    root: &Path,
    pairs: &[(String, String)],
    cancel: &AtomicBool,
) -> Result<Vec<Row>, String> {
    let mut files = Vec::new();
    plan(root, pairs, &Known::new(), &mut files, &|_| false, cancel)
}

/// [`expand`] for a preview, with what the engine said some binary containers name. What other
/// files of text say of a moved one is written anew into `files`.
pub(in super::super) fn expand_known(
    root: &Path,
    pairs: &[(String, String)],
    known: &Known,
    files: &mut Vec<Replace>,
    cancel: &AtomicBool,
) -> Result<Vec<Row>, String> {
    plan(root, pairs, known, files, &|_| true, cancel)
}

fn plan(
    root: &Path,
    pairs: &[(String, String)],
    known: &Known,
    files: &mut Vec<Replace>,
    may: &dyn Fn(&str) -> bool,
    cancel: &AtomicBool,
) -> Result<Vec<Row>, String> {
    let mut rows: Vec<Row> = Vec::new();
    let mut primaries = Vec::new();
    for (from, to) in pairs {
        let (from, to) = (inside(from)?, inside(to)?);
        unmanaged(&from, &to)?;
        untouched(root, &from)?;
        untouched(root, &to)?;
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
        let kind = refs::extension_of(&from);
        if !ADMITTED.contains(&kind.as_str()) {
            return Err(["Not a resource a tool moves: res://", &from].concat());
        }
        if refs::extension_of(&to) != kind {
            return Err(["A moved file keeps its type: res://", &to].concat());
        }
        relocation(&from, &to)?;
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
    refs::holding(root, &primaries, known, files, may, cancel)?;
    Ok(rows)
}

/// Whether `row` may be done now: the file is the one that was seen and the destination is free.
pub fn ready(root: &Path, row: &Row) -> Result<(), String> {
    unmanaged(&row.from, &row.to)?;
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

/// A binary file that changes folders may name what would no longer be where it says.
fn relocation(from: &str, to: &str) -> Result<(), String> {
    if folder_of(from) != folder_of(to) && refs::opaque(from) {
        return Err([
            from,
            " is binary and what it refers to cannot be checked, so it stays in its folder",
        ]
        .concat());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
