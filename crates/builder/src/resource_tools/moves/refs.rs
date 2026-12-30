//! What the files of a project name, and whether one of them holds a file that would move. What
//! cannot be looked into is taken to hold it.

use super::rewrite::{Because, Moved, retold};
use super::{Known, OWN, key, ordinary, read, single};
use crate::paths;
use crate::project::{Text, project_files};
use crate::resource_tools::Replace;
use crate::resource_tools::others::untouched;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use visual::document::{decode, encode};
use visual::graph::{Given, Kind, Literal, Service};

/// Files that can name another by its path or its unique id.
pub(super) const NAMING: [&str; 26] = [
    "anim",
    "lmbake",
    "material",
    "mesh",
    "meshlib",
    "multimesh",
    "stylebox",
    "theme",
    "blend",
    "cfg",
    "fbx",
    "fwdoc",
    "gdextension",
    "gdshader",
    "gdshaderinc",
    "glb",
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
/// Binary resources, which name what they use by its path.
pub(super) const BINARY: [&str; 10] = [
    "res",
    "scn",
    "anim",
    "lmbake",
    "material",
    "mesh",
    "meshlib",
    "multimesh",
    "stylebox",
    "theme",
];
/// Containers that can name files beside and below them, and are not text.
const CONTAINERS: [&str; 3] = ["blend", "fbx", "glb"];

/// `base/path` without `.` and `..`, or nothing when it climbs out of the project.
pub(in super::super) fn joined(base: &str, path: &str) -> Option<String> {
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

/// What a file in `base` names by `path`, as a name inside the project.
pub(in super::super) fn resolved(base: &str, path: &str) -> Option<String> {
    if let Some(inside) = path.strip_prefix("res://") {
        return joined("", inside);
    }
    if path.contains("://") || path.starts_with('/') || path.starts_with("data:") {
        return None;
    }
    joined(base, path)
}

pub(in super::super) fn folder_of(relative: &str) -> &str {
    relative.rsplit_once('/').map_or("", |(folder, _)| folder)
}

pub(super) fn extension_of(relative: &str) -> String {
    let name = relative.rsplit('/').next().map_or("", str::trim);
    name.rsplit_once('.')
        .map_or_else(String::new, |(_, held)| held.to_ascii_lowercase())
}

/// Whether what `relative` refers to cannot be read from it.
pub(super) fn opaque(relative: &str) -> bool {
    let extension = extension_of(relative);
    BINARY.contains(&extension.as_str()) || CONTAINERS.contains(&extension.as_str())
}

/// The unique id a file has: in its own header, beside it, or in the record of its import.
pub(super) fn unique_id(root: &Path, relative: &str) -> Result<Option<String>, String> {
    let unread = |name: &str| ["Not read, so nothing moves: res://", name].concat();
    let mut found = BTreeSet::new();
    let own = matches!(extension_of(relative).as_str(), "tscn" | "tres").then_some("");
    for end in own.into_iter().chain([".uid", ".import"]) {
        let name = [relative, end].concat();
        let path = root.join(&name);
        if !paths::present(&path).map_err(|_| unread(&name))? {
            continue;
        }
        let source = String::from_utf8(read(&path)?).map_err(|_| unread(&name))?;
        if end == ".uid" {
            found.insert(source.trim().to_owned());
            continue;
        }
        let text = Text::read(source).map_err(|_| unread(&name))?;
        if end.is_empty() {
            let headers = text
                .sections
                .iter()
                .filter(|held| matches!(text.tag(held), "gd_scene" | "gd_resource"));
            found.extend(headers.filter_map(|held| text.named(held, "uid")));
        } else if let Some(remap) = text.section("remap")
            && let Some(value) = text.value(remap, "uid")
        {
            found.insert(value.trim().trim_matches('"').to_owned());
        }
    }
    found.retain(|id| id.strip_prefix("uid://").is_some_and(|id| !id.is_empty()));
    if found.len() > 1 {
        return Err([
            "res://",
            relative,
            " has two different unique ids, so it stays",
        ]
        .concat());
    }
    Ok(found.pop_first())
}

/// A document of a tool without the paths it only gives to a move: what is left of it is use.
pub(super) fn without_moves(source: &str) -> Option<String> {
    let mut document = decode(source).ok()?;
    if !document.symbols.settings.tool {
        return Some(source.to_owned());
    }
    for graph in &mut document.graphs {
        let moves = |kind: Kind| matches!(kind, Kind::Service(Service::Rename, _));
        let data = &mut graph.data;
        let moving: BTreeSet<usize> = data
            .nodes
            .iter()
            .filter(|node| moves(node.kind))
            .map(|node| node.id)
            .collect();
        let feeds = |id: usize| {
            let mut to = data
                .edges
                .iter()
                .filter(|edge| edge.from.0 == id)
                .peekable();
            to.peek().is_some() && to.all(|edge| moving.contains(&edge.to.0))
        };
        let only: BTreeSet<usize> = data
            .nodes
            .iter()
            .map(|node| node.id)
            .filter(|id| feeds(*id))
            .collect();
        for node in &mut data.nodes {
            if moving.contains(&node.id) {
                node.given = Given::default();
            }
            if only.contains(&node.id) && matches!(node.literal, Some(Literal::Text(_))) {
                node.literal = Some(Literal::Text("".into()));
            }
        }
    }
    encode(&document).ok()
}

/// Whether a dependency list would show `relative`: the engine imports it, or reads it as a
/// resource. A raw file a model reads is not one.
fn listable(root: &Path, relative: &str) -> bool {
    matches!(
        extension_of(relative).as_str(),
        "gdshader" | "tres" | "tscn"
    ) || root.join([relative, ".import"].concat()).is_file()
}

/// Why the files cannot move, or nothing when what other files of the project say of them can be
/// written anew: by path in text, which is added to `files` when `may` allows writing that file.
/// A file already there is written over what it would hold. A unique id moves with its file, so
/// text that names one only by it stays true. A path a program puts together as it runs cannot be
/// seen: that is the limit of this look, and what the author is told to check.
pub(super) fn holding(
    root: &Path,
    primaries: &[(String, String)],
    known: &Known,
    files: &mut Vec<Replace>,
    may: &dyn Fn(&str) -> bool,
    cancel: &AtomicBool,
) -> Result<(), String> {
    if primaries.is_empty() {
        return Ok(());
    }
    let mut wanted: Vec<(&str, Vec<String>)> = Vec::new();
    let mut moved = Moved::new();
    for (from, to) in primaries {
        let mut names = vec![["res://", from].concat()];
        names.extend(unique_id(root, from)?);
        wanted.push((from, names));
        moved.insert(from, to);
    }
    let all = project_files(root, &NAMING, cancel).map_err(|error| error.to_string())?;
    for path in all {
        let relative = path
            .strip_prefix(root)
            .map_err(|_| String::from("A file outside the project"))?
            .to_string_lossy()
            .replace('\\', "/");
        let extension = extension_of(&relative);
        // What a moved file that is not text names was settled by where it may go.
        if moved.contains_key(relative.as_str()) && opaque(&relative) {
            continue;
        }
        let unchecked = |from: &str| {
            [
                "res://",
                &relative,
                " is binary and what it refers to cannot be checked, so res://",
                from,
                " stays where it is",
            ]
            .concat()
        };
        let refers = |from: &str| {
            [
                "res://",
                &relative,
                " refers to res://",
                from,
                ". Nothing moves: change that reference in res://",
                &relative,
                " first, then Preview again",
            ]
            .concat()
        };
        // A container names what the engine listed for it. What is beside or below one that was
        // not listed, or that the engine never lists, may be named without it showing.
        if CONTAINERS.contains(&extension.as_str()) {
            let folder = key(folder_of(&relative));
            let listed = known.get(&relative);
            for (from, names) in &wanted {
                let named = listed.is_some_and(|held| {
                    let mut parts = held.iter().flat_map(|held| held.split("::"));
                    parts.any(|part| names.iter().any(|name| key(name) == key(part)))
                });
                if named {
                    return Err(refers(from));
                }
                let reached = folder.is_empty() || key(from).starts_with(&[&folder, "/"].concat());
                if reached && (listed.is_none() || !listable(root, from)) {
                    return Err(unchecked(from));
                }
            }
            continue;
        }
        let bytes = read(&path)?;
        if BINARY.contains(&extension.as_str()) {
            let named = wanted.iter().find(|(_, names)| {
                names.iter().any(|name| {
                    bytes
                        .windows(name.len())
                        .any(|window| window == name.as_bytes())
                })
            });
            match (named, wanted.first()) {
                (Some((from, _)), _) => return Err(refers(from)),
                (None, Some((from, _))) => return Err(unchecked(from)),
                (None, None) => continue,
            }
        }
        let unread = || ["Not read, so nothing moves: res://", &relative].concat();
        let held = files.iter().position(|held| held.path == relative);
        let source = held
            .and_then(|at| files.get(at))
            .map_or(&bytes, |held| &held.after);
        let mut text = String::from_utf8_lossy(source).into_owned();
        // Only a text that reads whole is written back.
        let whole = text.as_bytes() == source;
        if extension == "fwdoc" {
            text = without_moves(&text).ok_or_else(unread)?;
        }
        let why = |because| match because {
            Because::Unread => unread(),
            Because::Refers(from) => refers(&from),
            Because::Relative(path) => [
                &relative,
                " has a relative reference to ",
                &path,
                ". Nothing moves: change it to a res:// path in res://",
                &relative,
                " first, then Preview again",
            ]
            .concat(),
        };
        let Some((after, because)) = retold(root, &relative, &text, &moved).map_err(why)? else {
            continue;
        };
        if !whole {
            return Err(unread());
        }
        if !may(&relative) {
            return Err(why(because));
        }
        writable(root, &relative)?;
        match held.and_then(|at| files.get_mut(at)) {
            Some(held) => held.after = after.into_bytes(),
            None => files.push(Replace {
                path: relative,
                before: bytes,
                after: after.into_bytes(),
            }),
        }
    }
    Ok(())
}

/// Whether the references of `relative` may be written: the file is one of the game's own.
fn writable(root: &Path, relative: &str) -> Result<(), String> {
    untouched(root, relative)?;
    let ours = relative
        .split('/')
        .any(|part| OWN.contains(&key(part).as_str()));
    if ours || !ordinary(root, relative, Some(false)) || !single(&root.join(relative)) {
        return Err([
            "res://",
            relative,
            " names a moved file and is not one Frameworks writes, so nothing moves",
        ]
        .concat());
    }
    Ok(())
}
