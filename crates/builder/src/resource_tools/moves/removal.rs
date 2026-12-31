//! Taking asset files away: which files nothing names, what names the ones asked about, and the
//! removal itself. A file that is named stays; so does one something might name and that cannot
//! be looked into.

use super::refs::extension_of;
use super::users::{Target, users};
use super::{ADMITTED, BESIDE, inside, key, ordinary, read, single, sum_of};
use crate::paths;
use crate::project::{IGNORED, project_files};
use crate::resource_tools::others::untouched;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// A file that names one asked about, as `res://…`.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Referencer {
    pub path: String,
    /// False when it cannot be looked into, and so is taken to name the file.
    pub read: bool,
}

/// A file that would be taken away, and what it held when it was seen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Doomed {
    pub path: String,
    pub size: u64,
    pub sum: u64,
}

/// A file asked about that stays, and what names it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Used {
    pub path: String,
    pub by: Vec<Referencer>,
}

/// What deleting some files would take, and what stops it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Removal {
    /// Each file asked about, with the sidecars beside it.
    pub files: Vec<Doomed>,
    pub used: Vec<Used>,
}

impl Removal {
    /// Everything that goes, with what it holds: another text means the files changed.
    pub fn manifest(&self) -> String {
        let rows = self.files.iter().map(|held| {
            let (size, sum) = (held.size.to_string(), held.sum.to_string());
            [&held.path, "\n", &size, " ", &sum, "\n"].concat()
        });
        rows.collect()
    }

    /// Why nothing goes, when a file is named.
    pub fn held(&self) -> Option<String> {
        let rows = self.used.iter().map(|used| {
            let by = used.by.iter().map(|by| {
                let unread = if by.read {
                    ""
                } else {
                    " (cannot be looked into)"
                };
                [by.path.as_str(), unread].concat()
            });
            let by: Vec<String> = by.collect();
            [used.path.as_str(), " is used by ", &by.join(", ")].concat()
        });
        let rows: Vec<String> = rows.collect();
        (!rows.is_empty()).then(|| rows.join("; "))
    }
}

/// Why nothing can be said of what was asked.
#[derive(Debug, Eq, PartialEq)]
pub enum Kept {
    Missing(String),
    Protected(String),
    Unread(String),
}

impl std::fmt::Display for Kept {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing(why) | Self::Protected(why) | Self::Unread(why) => out.write_str(why),
        }
    }
}

impl std::error::Error for Kept {}

/// The files nothing names.
#[derive(Debug, Default)]
pub struct Unused {
    pub assets: Vec<Doomed>,
    /// Every asset file that may be asked about, named or not.
    pub files: Vec<String>,
    /// Files that cannot be looked into, and so keep what they could name out of the list.
    pub unread: Vec<String>,
}

/// Whether a folder above `relative` is one the engine does not read.
fn ignored(root: &Path, relative: &str) -> bool {
    let above = Path::new(relative).ancestors().skip(1);
    above
        .filter(|folder| !folder.as_os_str().is_empty())
        .any(|folder| root.join(folder).join(IGNORED).exists())
}

/// `res://a/b` as `a/b`, when that is a file of the game that may be deleted.
fn deletable(root: &Path, asked: &str) -> Result<String, Kept> {
    let relative = inside(asked).map_err(Kept::Protected)?;
    untouched(root, &relative).map_err(Kept::Protected)?;
    if ignored(root, &relative) {
        let why = ["The engine does not read the folder of ", asked].concat();
        return Err(Kept::Protected(why));
    }
    if !ADMITTED.contains(&extension_of(&relative).as_str()) {
        let why = ["Not an asset file (a sidecar goes with its file): ", asked].concat();
        return Err(Kept::Protected(why));
    }
    if !root.join(&relative).is_file() {
        return Err(Kept::Missing(["The project has no file ", asked].concat()));
    }
    Ok(relative)
}

/// The file at `relative` as it is now, when it can be taken away.
fn doomed(root: &Path, relative: &str) -> Result<Doomed, Kept> {
    let path = root.join(relative);
    let refused = |why: &str| Kept::Protected([why, ": res://", relative].concat());
    if !ordinary(root, relative, Some(false)) || !single(&path) {
        return Err(refused("Not a file Frameworks can delete"));
    }
    let found = fs::metadata(&path).map_err(|_| refused("Not read"))?;
    if found.permissions().readonly() {
        return Err(refused("The file is read-only"));
    }
    let bytes = read(&path).map_err(Kept::Unread)?;
    Ok(Doomed {
        path: ["res://", relative].concat(),
        size: bytes.len() as u64,
        sum: sum_of(&bytes),
    })
}

/// What deleting `asked` would take, the sidecars and what its import wrote into the project
/// included, and which files name them. Files that go together do not hold each other.
pub fn asset_removal(root: &Path, asked: &[String], cancel: &AtomicBool) -> Result<Removal, Kept> {
    let mut leaving = BTreeSet::new();
    let mut targets: Vec<Target> = Vec::new();
    let mut files = Vec::new();
    for asked in asked {
        let relative = deletable(root, asked)?;
        if leaving.contains(&key(&relative)) {
            continue;
        }
        let target = Target::of(root, relative).map_err(Kept::Unread)?;
        for name in &target.names {
            for end in BESIDE {
                let held = [name, end].concat();
                let present = paths::present(&root.join(&held));
                let present = present.map_err(|error| Kept::Unread(error.to_string()))?;
                if present && leaving.insert(key(&held)) {
                    files.push(doomed(root, &held)?);
                }
            }
        }
        targets.push(target);
    }
    let found = users(root, &targets, &leaving, cancel).map_err(Kept::Unread)?;
    let used = targets.iter().zip(found).filter(|(_, by)| !by.is_empty());
    let used = used.map(|(target, by)| Used {
        path: ["res://", &target.relative].concat(),
        by: by.into_iter().collect(),
    });
    Ok(Removal {
        used: used.collect(),
        files,
    })
}

/// The asset files of the game that nothing names. One only another unused file names is not
/// among them until that one is gone.
pub fn unused_assets(root: &Path, cancel: &AtomicBool) -> Result<Unused, String> {
    let all = project_files(root, &ADMITTED, cancel).map_err(|error| error.to_string())?;
    let mut targets = Vec::new();
    let mut unread = BTreeSet::new();
    for path in all {
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let asked = ["res://", &relative.to_string_lossy().replace('\\', "/")].concat();
        if let Ok(relative) = deletable(root, &asked) {
            // One whose own records cannot be read is told, not offered.
            match Target::of(root, relative) {
                Ok(target) => targets.push(target),
                Err(_) => {
                    unread.insert(asked);
                }
            }
        }
    }
    let found = users(root, &targets, &BTreeSet::new(), cancel)?;
    let mut unused = Unused::default();
    for (target, by) in targets.iter().zip(found) {
        unused.files.push(["res://", &target.relative].concat());
        unread.extend(by.iter().filter(|by| !by.read).map(|by| by.path.clone()));
        if by.is_empty() {
            // One that cannot be deleted is told, not offered.
            match doomed(root, &target.relative) {
                Ok(held) => unused.assets.push(held),
                Err(_) => {
                    unread.insert(["res://", &target.relative].concat());
                }
            }
        }
    }
    unused.unread = unread.into_iter().collect();
    Ok(unused)
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    let said = |error: std::io::Error| [&to.to_string_lossy(), ": ", &error.to_string()].concat();
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder).map_err(said)?;
    }
    fs::copy(from, to).map(drop).map_err(said)
}

/// Delete what deleting `asked` takes, after a copy of each file is kept under `keep`: the one
/// place that takes asset files away. Nothing goes when a file of the project names one of them,
/// or when they are no longer what `shown` said. All go or none: one that cannot be removed puts
/// the others back.
pub fn remove_assets(
    root: &Path,
    asked: &[String],
    shown: &Removal,
    keep: &Path,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let now = asset_removal(root, asked, cancel).map_err(|why| why.to_string())?;
    if let Some(why) = now.held() {
        return Err(why);
    }
    if now != *shown {
        let why = "The files or what names them changed · look again";
        return Err(why.to_owned());
    }
    let mut held = Vec::new();
    for file in &now.files {
        let relative = inside(&file.path)?;
        let (from, to) = (root.join(&relative), keep.join(&relative));
        copy(&from, &to)?;
        held.push((from, to));
    }
    for (at, (from, _)) in held.iter().enumerate() {
        if let Err(error) = fs::remove_file(from) {
            for (from, kept) in held.iter().take(at) {
                copy(kept, from)?;
            }
            return Err([&from.to_string_lossy(), ": ", &error.to_string()].concat());
        }
    }
    Ok(())
}
