//! What the files of a project name, and whether one of them holds a file that would move. What
//! cannot be looked into is taken to hold it.

use super::{BESIDE, Known, key, read};
use crate::json::{self, Json};
use crate::paths;
use crate::project::{Text, project_files};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use visual::document::{decode, encode};
use visual::graph::{Given, Kind, Literal, Service};

/// Files that can name another by its path or its unique id.
const NAMING: [&str; 26] = [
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
const BINARY: [&str; 10] = [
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

/// The paths a scene or a resource of text names, or nothing when it is not one.
pub(in super::super) fn external(source: &str) -> Option<Vec<String>> {
    let text = Text::read(source.to_owned()).ok()?;
    let held = text.sections.iter();
    let held = held.filter(|section| text.tag(section) == "ext_resource");
    Some(
        held.filter_map(|section| text.named(section, "path"))
            .collect(),
    )
}

/// The texture a line of a material names, after the options before it. A name keeps its spaces.
fn textures(line: &str) -> Vec<String> {
    let Some((keyword, after)) = line.trim().split_once(char::is_whitespace) else {
        return Vec::new();
    };
    let keyword = keyword.to_ascii_lowercase();
    let textured = keyword.starts_with("map_")
        || matches!(
            keyword.as_str(),
            "bump" | "disp" | "decal" | "refl" | "norm"
        );
    if !textured {
        return Vec::new();
    }
    let mut rest = after.trim();
    while let Some((option, after)) = rest.split_once(char::is_whitespace)
        && option.starts_with('-')
    {
        let most = match option {
            "-o" | "-s" | "-t" => 3,
            "-mm" => 2,
            "-blendu" | "-blendv" | "-bm" | "-boost" | "-cc" | "-clamp" | "-imfchan"
            | "-texres" | "-type" => 1,
            // What it takes is not known: the whole and its last word are both looked for.
            _ => {
                let last = rest.split_whitespace().last();
                return [Some(rest), last]
                    .into_iter()
                    .flatten()
                    .map(str::to_owned)
                    .collect();
            }
        };
        rest = after.trim_start();
        for _ in 0..most {
            let Some((value, after)) = rest.split_once(char::is_whitespace) else {
                break;
            };
            if most == 3 && value.parse::<f64>().is_err() {
                break;
            }
            rest = after.trim_start();
        }
    }
    vec![rest.to_owned()]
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

/// What a file of each kind names by a path, or nothing when it cannot be read as its kind.
pub(super) fn written(extension: &str, text: &str) -> Option<Vec<String>> {
    let mut found = Vec::new();
    match extension {
        "tscn" | "tres" => found = external(text)?,
        "gltf" => {
            let held = json::parse(text)?;
            for list in ["buffers", "images"] {
                let rows = held.get(list).map_or(&[][..], Json::list);
                let uris = rows.iter().filter_map(|row| row.get("uri"));
                found.extend(uris.filter_map(Json::text).map(uri_decoded));
            }
        }
        "gdshader" | "gdshaderinc" => {
            let lines = text.lines().map(str::trim_start);
            let included = lines.filter(|line| line.starts_with("#include"));
            found.extend(included.filter_map(|line| line.split('"').nth(1).map(str::to_owned)));
        }
        // One name with spaces, or several names: both are looked for.
        "obj" => {
            for line in text.lines() {
                if let Some(rest) = line.trim().strip_prefix("mtllib") {
                    found.push(rest.trim().to_owned());
                    found.extend(rest.split_whitespace().map(str::to_owned));
                }
            }
        }
        "mtl" => found.extend(text.lines().flat_map(textures)),
        _ => {}
    }
    found.retain(|path| !path.is_empty());
    Some(found)
}

/// The unique id a file has: in its own header, beside it, or in the record of its import.
fn unique_id(root: &Path, relative: &str) -> Result<Option<String>, String> {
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
fn without_moves(source: &str) -> Option<String> {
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

/// Why the files cannot move, or nothing when no other file of the project names them, by path or
/// by unique id. A path a program puts together as it runs cannot be seen: that is the limit of
/// this look, and what the author is told to check.
pub(super) fn holding(
    root: &Path,
    primaries: &[(String, String)],
    known: &Known,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let mut wanted: Vec<(&str, Vec<String>)> = Vec::new();
    for (from, _) in primaries {
        let mut names = vec![["res://", from].concat()];
        names.extend(unique_id(root, from)?);
        wanted.push((from, names));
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
        let extension = extension_of(&relative);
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
        let mut text = String::from_utf8_lossy(&bytes).into_owned();
        if extension == "fwdoc" {
            text = without_moves(&text).ok_or_else(unread)?;
        }
        let relatives = written(&extension, &text).ok_or_else(unread)?;
        for (from, names) in &wanted {
            let direct = names.iter().any(|name| text.contains(name.as_str()));
            let by_path = relatives
                .iter()
                .any(|path| resolved(folder_of(&relative), path).as_deref() == Some(*from));
            if direct || by_path {
                return Err(refers(from));
            }
        }
    }
    Ok(())
}
