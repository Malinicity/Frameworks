//! Which files of a project name each of some files. The names are those a move looks for and
//! are read the same way; a unique id counts too, since nothing takes it elsewhere when its file
//! goes. What cannot be looked into is taken to hold the file. A path a program puts together as
//! it runs cannot be seen.

use super::refs::{BINARY, NAMING, extension_of, folder_of, resolved, unique_id, without_moves};
use super::removal::Referencer;
use super::rewrite::{Moved, named, quoted_strings};
use super::written::written;
use super::{BESIDE, key, read};
use crate::project::{Text, project_files, recorded_pictures};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// Files of text that can name another and are never moved by a tool.
const MORE: [&str; 7] = ["rs", "gd", "dae", "escn", "fnt", "csv", "txt"];
/// What a model can keep apart from it.
const PICTURES: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
/// The choice of a model import that keeps each picture as a file of its own.
const EXTRACTS: &str = "1";
/// The audio buses the engine loads without any file saying so.
const BUSES: &str = "default_bus_layout.tres";

/// A file that is asked about, by its names inside the project.
pub(super) struct Target {
    pub relative: String,
    /// The file itself and what its import writes into the project.
    pub names: Vec<String>,
    uid: Option<String>,
}

/// The files the import record of `relative` says were written into the project for it.
fn outputs(root: &Path, relative: &str) -> Result<Vec<String>, String> {
    let record = root.join([relative, ".import"].concat());
    if !record.is_file() {
        return Ok(Vec::new());
    }
    let source = String::from_utf8_lossy(&read(&record)?).into_owned();
    let text = Text::read(source)
        .map_err(|_| ["The import record is not readable: res://", relative].concat())?;
    let held = text
        .section("deps")
        .and_then(|deps| text.value(deps, "dest_files"));
    let files = held.map_or_else(Vec::new, quoted_strings);
    Ok(files
        .into_iter()
        .filter_map(|(_, path)| resolved("", path.strip_prefix("res://")?))
        .filter(|path| !path.starts_with(".godot/") && root.join(path).is_file())
        .collect())
}

impl Target {
    pub fn of(root: &Path, relative: String) -> Result<Self, String> {
        let mut names = Vec::from([relative.clone()]);
        names.extend(outputs(root, &relative)?);
        Ok(Self {
            uid: unique_id(root, &relative)?,
            names,
            relative,
        })
    }
}

fn file_name(relative: &str) -> &str {
    relative.rsplit_once('/').map_or(relative, |(_, name)| name)
}

fn holds(bytes: &[u8], wanted: &[u8]) -> bool {
    !wanted.is_empty() && bytes.windows(wanted.len()).any(|held| held == wanted)
}

/// The number a binary resource writes for the unique id `text`.
fn number(text: &str) -> Option<[u8; 8]> {
    let digits = text.strip_prefix("uid://")?;
    let mut number: u64 = 0;
    for letter in digits.bytes() {
        let digit = match letter {
            b'a'..=b'y' => letter - b'a',
            b'0'..=b'8' => letter - b'0' + 25,
            _ => return None,
        };
        number = number.wrapping_mul(34).wrapping_add(u64::from(digit));
    }
    Some((number & 0x7FFF_FFFF_FFFF_FFFF).to_le_bytes())
}

/// Whether `text` holds `uid` whole, not as the start of a longer one.
fn holds_uid(text: &str, uid: &str) -> bool {
    text.match_indices(uid).any(|(at, _)| {
        let after = text
            .get(at + uid.len()..)
            .and_then(|rest| rest.chars().next());
        !after.is_some_and(|held| held.is_ascii_alphanumeric())
    })
}

/// How a file in `folder` names `target` by a relative path.
fn from_folder(folder: &str, target: &str) -> String {
    let from: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    let to: Vec<&str> = target.split('/').collect();
    let above = to.iter().take(to.len().saturating_sub(1));
    let shared = from.iter().zip(above).take_while(|(a, b)| a == b).count();
    let mut parts = vec![".."; from.len() - shared];
    parts.extend(to.iter().skip(shared));
    parts.join("/")
}

/// A file that may name others, with what it holds.
struct Holder {
    relative: String,
    extension: String,
    bytes: Vec<u8>,
}

/// A binary resource that is not compressed names a file by its path or its unique id.
fn in_binary(holder: &Holder, target: &Target) -> Option<bool> {
    if !holder.bytes.starts_with(b"RSRC") {
        return None;
    }
    let lower = holder.bytes.to_ascii_lowercase();
    let folder = key(folder_of(&holder.relative));
    let named = target.names.iter().any(|name| {
        let name = key(name);
        let whole = ["res://", &name, "\0"].concat();
        let beside = from_folder(&folder, &name);
        let relative = u32::try_from(beside.len() + 1).ok().map(|length| {
            let mut relative = length.to_le_bytes().to_vec();
            relative.extend(beside.bytes());
            relative.push(0);
            relative
        });
        holds(&lower, whole.as_bytes()) || relative.is_some_and(|held| holds(&lower, &held))
    });
    let by_id = target.uid.as_deref().is_some_and(|uid| {
        holds(&holder.bytes, uid.as_bytes())
            || number(uid).is_some_and(|number| holds(&holder.bytes, &number))
    });
    Some(named || by_id)
}

/// A model that is not text: whether it names the file, or nothing when that cannot be told.
fn in_model(holder: &Holder, target: &Target) -> Option<bool> {
    let folder = folder_of(&holder.relative);
    if holder.extension == "glb" {
        if !holder.bytes.starts_with(b"glTF") {
            return None;
        }
        let uris = ["buffers", "images"]
            .into_iter()
            .flat_map(|list| crate::project::named(&holder.bytes, list));
        let paths: Vec<String> = uris.filter_map(|uri| resolved(folder, &uri)).collect();
        return Some(target.names.iter().any(|name| {
            let name = key(name);
            paths.iter().any(|path| key(path) == name)
        }));
    }
    // FBX writes its paths as they are; a BLEND only when it is not compressed.
    if holder.extension == "blend" && !holder.bytes.starts_with(b"BLENDER") {
        let reached =
            folder.is_empty() || key(&target.relative).starts_with(&[&key(folder), "/"].concat());
        return (!reached).then_some(false);
    }
    let lower = holder.bytes.to_ascii_lowercase();
    Some(
        target
            .names
            .iter()
            .any(|name| holds(&lower, key(file_name(name)).as_bytes())),
    )
}

/// A file of text: its text, the same in small letters, and what it names.
struct Said {
    lower: String,
    /// The paths its kind writes, or nothing when it cannot be read as its kind.
    paths: Option<Vec<String>>,
    quoted: Vec<String>,
}

impl Said {
    fn of(holder: &Holder) -> Self {
        let mut text = String::from_utf8_lossy(&holder.bytes).into_owned();
        // The paths a tool only gives to a move are not use.
        if holder.extension == "fwdoc"
            && let Some(used) = without_moves(&text)
        {
            text = used;
        }
        Self {
            lower: text.to_ascii_lowercase(),
            paths: written(&holder.extension, &text),
            quoted: quoted_strings(&text)
                .into_iter()
                .map(|(_, held)| held)
                .collect(),
        }
    }

    /// Whether it names the file, or nothing when that cannot be told.
    fn names(&self, root: &Path, holder: &Holder, target: &Target) -> Option<bool> {
        let by_id = target
            .uid
            .as_deref()
            .is_some_and(|uid| holds_uid(&self.lower, &key(uid)));
        // A glTF spells the letters of a URI its own way; the others hold the name of the file.
        let may = holder.extension == "gltf"
            || target
                .names
                .iter()
                .any(|name| self.lower.contains(&key(file_name(name))));
        if by_id || !may {
            return Some(by_id);
        }
        let folder = folder_of(&holder.relative);
        for name in &target.names {
            let name = key(name);
            let moved = Moved::from([(name.as_str(), name.as_str())]);
            let same = |path: &str| resolved(folder, path).is_some_and(|held| key(&held) == name);
            let program = holder.extension == "rs";
            let ending = |path: &str| {
                !path.starts_with("res://") && file_name(&key(path)) == file_name(&name)
            };
            if named(root, &self.lower, &moved).is_some()
                || self.quoted.iter().any(|path| same(path))
                // A module may put the folder before the name in another way.
                || program && self.quoted.iter().any(|path| ending(path))
                // A Collada model writes its paths between tags, and a bitmap font may write the
                // names of its pages as bytes.
                || matches!(holder.extension.as_str(), "dae" | "fnt")
                    && self.lower.contains(&key(file_name(&name)))
                || self.paths.iter().flatten().any(|path| same(path))
            {
                return Some(true);
            }
        }
        self.paths.as_ref().map(|_| false)
    }
}

/// The pictures each model still keeps apart from it, and so reads again when it is imported,
/// and whether its record could be read to say so.
fn extracting(
    root: &Path,
    record: &Holder,
    targets: &[Target],
) -> Result<(Vec<usize>, bool), String> {
    let Some(model) = record.relative.strip_suffix(".import") else {
        return Ok((Vec::new(), true));
    };
    let source = String::from_utf8_lossy(&record.bytes).into_owned();
    let text = Text::read(source);
    let read = text.is_ok();
    // A model whose record cannot be read may extract: its pictures are not given up.
    let extracts = text.map_or_else(
        |_| {
            matches!(
                extension_of(model).as_str(),
                "blend" | "fbx" | "glb" | "gltf"
            )
        },
        |text| {
            text.section("params").is_some_and(|params| {
                params.entries.iter().any(|entry| {
                    text.at(&entry.key).ends_with("/embedded_image_handling")
                        && text.at(&entry.value).trim() == EXTRACTS
                })
            })
        },
    );
    if !extracts {
        return Ok((Vec::new(), true));
    }
    let recorded = recorded_pictures(root, model).map_err(|error| error.to_string())?;
    let stem = model.rsplit_once('.').map_or(model, |(stem, _)| stem);
    let stem = key(&[stem, "_"].concat());
    let held = targets.iter().enumerate().filter(|(_, target)| {
        let name = key(&target.relative);
        // Without the record of the engine, the name is what tells.
        if recorded.is_empty() {
            PICTURES.contains(&extension_of(&name).as_str())
                && folder_of(&name) == folder_of(&stem)
                && name.starts_with(&stem)
        } else {
            recorded.iter().any(|held| key(held) == name)
        }
    });
    Ok((held.map(|(at, _)| at).collect(), read))
}

/// Who names each of `targets`, in their order. A file among `leaving` holds nothing: it goes too.
pub(super) fn users(
    root: &Path,
    targets: &[Target],
    leaving: &BTreeSet<String>,
    cancel: &AtomicBool,
) -> Result<Vec<BTreeSet<Referencer>>, String> {
    let mut found: BTreeMap<usize, BTreeSet<Referencer>> = BTreeMap::new();
    let mut hold = |at: usize, by: &str, read: bool| {
        let path = ["res://", by].concat();
        found
            .entry(at)
            .or_default()
            .insert(Referencer { path, read });
    };
    if let Some(at) = targets.iter().position(|held| key(&held.relative) == BUSES)
        && root.join("project.godot").is_file()
    {
        hold(at, "project.godot", true);
    }
    let kinds: Vec<&str> = NAMING.into_iter().chain(MORE).collect();
    for path in project_files(root, &kinds, cancel).map_err(|error| error.to_string())? {
        let relative = path
            .strip_prefix(root)
            .map_err(|_| String::from("A file outside the project"))?
            .to_string_lossy()
            .replace('\\', "/");
        if leaving.contains(&key(&relative)) {
            continue;
        }
        let extension = extension_of(&relative);
        let Ok(bytes) = read(&path) else {
            for at in 0..targets.len() {
                hold(at, &relative, false);
            }
            continue;
        };
        let holder = Holder {
            relative,
            extension,
            bytes,
        };
        let kind = holder.extension.as_str();
        let binary = BINARY.contains(&kind);
        let model = matches!(kind, "blend" | "fbx" | "glb");
        let said = (!binary && !model).then(|| Said::of(&holder));
        if kind == "import" {
            let (kept, read) = extracting(root, &holder, targets)?;
            for at in kept {
                let model = holder.relative.trim_end_matches(".import");
                hold(at, model, read);
            }
        }
        for (at, target) in targets.iter().enumerate() {
            // What a file says of itself, or beside itself, holds nothing.
            let own = key(&holder.relative);
            let mut names = target.names.iter().map(|name| key(name));
            if names.any(|name| BESIDE.iter().any(|end| own == [&name, *end].concat())) {
                continue;
            }
            let names = match &said {
                Some(said) => said.names(root, &holder, target),
                None if binary => in_binary(&holder, target),
                None => in_model(&holder, target),
            };
            if names != Some(false) {
                hold(at, &holder.relative, names.is_some());
            }
        }
    }
    Ok((0..targets.len())
        .map(|at| found.remove(&at).into_iter().flatten().collect())
        .collect())
}
