//! What a file of text says once the moved files have their new names: every whole quoted
//! `res://` path of one is its new path, and every relative path of a scene, a resource or a
//! shader leads where it has to. What would still name a moved file stops the move.

use super::written::written;
use super::{BESIDE, folder_of, resolved};
use crate::project::{Text, unquoted};
use crate::resource_tools::quote;
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::Path;

/// The kinds whose references are written anew.
const REWRITTEN: [&str; 6] = ["gdshader", "gdshaderinc", "godot", "import", "tres", "tscn"];

/// The name each moved file had, and the one it gets.
pub(super) type Moved<'a> = BTreeMap<&'a str, &'a str>;

/// Why a file cannot stay as it is.
pub(super) enum Because {
    Unread,
    /// It names this moved file.
    Refers(String),
    /// It moves, and this relative path of it would lead elsewhere.
    Relative(String),
}

fn slice(text: &str, span: Range<usize>) -> &str {
    text.get(span).map_or("", |held| held)
}

/// The texts between quotes of `text`, each with where it is, quotes and all.
pub(super) fn quoted_strings(text: &str) -> Vec<(Range<usize>, String)> {
    let mut found = Vec::new();
    let (mut open, mut escaped) = (None, false);
    for (at, letter) in text.char_indices() {
        let Some(start) = open else {
            open = (letter == '"').then_some(at);
            continue;
        };
        if escaped || letter == '\\' {
            escaped = !escaped;
        } else if letter == '"' {
            open = None;
            let span = start..at + 1;
            let held = slice(text, span.clone());
            let value = match unquoted(held) {
                Some(said) => said,
                None => held.trim_matches('"').to_owned(),
            };
            found.push((span, value));
        }
    }
    found
}

/// The relative paths of a resource or a shader of text, each with where it is written.
fn relative_paths(extension: &str, source: &str) -> Option<Vec<(Range<usize>, String)>> {
    let mut found = Vec::new();
    match extension {
        "tscn" | "tres" => {
            let text = Text::read(source.to_owned()).ok()?;
            let held = text.sections.iter();
            for section in held.filter(|held| text.tag(held) == "ext_resource") {
                let Some(entry) = text.attribute(section, "path") else {
                    continue;
                };
                let path = unquoted(text.at(&entry.value))?;
                found.push((entry.value.clone(), path));
            }
        }
        "gdshader" | "gdshaderinc" => {
            let mut at = 0;
            for line in source.split_inclusive('\n') {
                if line.trim_start().starts_with("#include")
                    && let Some((span, path)) = quoted_strings(line).into_iter().next()
                {
                    found.push((at + span.start..at + span.end, path));
                }
                at += line.len();
            }
        }
        _ => {}
    }
    found.retain(|(_, path)| relative(path));
    Some(found)
}

fn relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains("://")
        && !path.starts_with('/')
        && !path.starts_with("data:")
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

/// The new path, when `value` is the whole path of a moved file. The settings of a project mark
/// an autoload with a star before its path.
fn renamed(value: &str, extension: &str, moved: &Moved<'_>) -> Option<String> {
    let starred = value.strip_prefix('*').filter(|_| extension == "godot");
    let star = if starred.is_some() { "*" } else { "" };
    let from = starred.map_or(value, |held| held).strip_prefix("res://")?;
    moved.get(from).map(|to| [star, "res://", to].concat())
}

/// Whether the whole of `value` is the path of a file that does not move: one whose name only
/// starts like that of a moved one.
fn another(root: &Path, value: &str, moved: &Moved<'_>) -> bool {
    let value = value.strip_prefix('*').map_or(value, |held| held);
    let Some(path) = value.strip_prefix("res://") else {
        return false;
    };
    let moves = moved
        .keys()
        .any(|from| BESIDE.iter().any(|end| path == [from, *end].concat()));
    // Windows reads a name with a dot or a space at its end as the one without.
    !moves
        && !path.ends_with(['.', ' '])
        && (moved.values().any(|to| *to == path) || root.join(path).is_file())
}

/// The first moved file `text` still names, between quotes or outside them.
pub(super) fn named<'a>(root: &Path, text: &str, moved: &Moved<'a>) -> Option<&'a str> {
    let strings = quoted_strings(text);
    moved.keys().copied().find(|from| {
        let name = ["res://", from].concat();
        let mut at = 0;
        for (span, value) in &strings {
            let before = slice(text, at..span.start);
            if before.contains(&name) || value.contains(&name) && !another(root, value, moved) {
                return true;
            }
            at = span.end;
        }
        slice(text, at..text.len()).contains(&name)
    })
}

fn edited(text: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|(span, _)| span.start);
    let (mut out, mut at) = (String::new(), 0);
    for (span, held) in &edits {
        out.push_str(slice(text, at..span.start));
        out.push_str(held);
        at = span.end;
    }
    out.push_str(slice(text, at..text.len()));
    out
}

/// `text` of `file` as it has to be once the files have moved, with why, or nothing when it says
/// the same; or why no writing of it is enough.
pub(super) fn retold(
    root: &Path,
    file: &str,
    text: &str,
    moved: &Moved<'_>,
) -> Result<Option<(String, Because)>, Because> {
    let extension = super::refs::extension_of(file);
    let own = moved.get(file);
    let (old, new) = (folder_of(file), folder_of(own.map_or(file, |to| *to)));
    // What a relative path leads to now, and what it has to lead to afterwards.
    let lost = |path: &str| {
        let target = resolved(old, path)?;
        let after = moved.get(target.as_str()).map(|to| (*to).to_owned());
        let after = match after {
            Some(to) => to,
            None => target.clone(),
        };
        (resolved(new, path).as_ref() != Some(&after)).then_some((target, after))
    };
    let why = |path: &str, target: String| match own {
        Some(_) => Because::Relative(path.to_owned()),
        None => Because::Refers(target),
    };
    let mut reason = None;
    let mut edits = Vec::new();
    if REWRITTEN.contains(&extension.as_str()) {
        for (span, value) in quoted_strings(text) {
            if let Some(to) = renamed(&value, &extension, moved) {
                edits.push((span, quote(&to)));
            }
        }
        for (span, path) in relative_paths(&extension, text).ok_or(Because::Unread)? {
            if let Some((target, after)) = lost(&path) {
                edits.push((span, quote(&from_folder(new, &after))));
                reason = Some(why(&path, target));
            }
        }
    } else {
        for path in written(&extension, text).ok_or(Because::Unread)? {
            if relative(&path)
                && let Some((target, _)) = lost(&path)
            {
                return Err(why(&path, target));
            }
        }
    }
    let after = edited(text, edits);
    if let Some(from) = named(root, &after, moved) {
        return Err(Because::Refers(from.to_owned()));
    }
    // A path that reaches a moved file by other steps is not the whole of its path.
    for path in written(&extension, &after).ok_or(Because::Unread)? {
        if path.starts_with("res://")
            && let Some(target) = resolved("", &path)
            && moved.contains_key(target.as_str())
        {
            return Err(Because::Refers(target));
        }
    }
    if after == text {
        return Ok(None);
    }
    let reason = match reason {
        Some(held) => held,
        None => Because::Refers(named(root, text, moved).map_or("", |held| held).to_owned()),
    };
    Ok(Some((after, reason)))
}
