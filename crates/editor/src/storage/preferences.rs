//! Personal preferences, kept in the user's state folder and never in
//! documents: how the interface looks, and where the engine and the user's
//! own project are.

use super::{Disk, Expect, Fs as _, StoreError, disk, publish};
use crate::theme::Contrast;
use std::path::{Path, PathBuf};
use visual::document::{GraphId, valid_graph_name};
use visual::graph::Position;
use visual::semantic::{MAX_MARKS, Mark};

#[cfg(test)]
mod tests;

const HEAD: &str = "frameworks-preferences 1";
const MAX_BYTES: usize = 256 * 1024;

/// What the user chose. Every field is optional by nature: what was never
/// chosen is the approved default, which for the engine and the project is
/// whatever the environment says.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Preferences {
    pub contrast: Contrast,
    /// Whether a compilation that fails leads to its first error at once.
    pub jump_to_errors: bool,
    /// The Godot executable the game is built against and run with.
    pub engine: Option<PathBuf>,
    /// The engine project Run starts; none runs the editor's own sandbox.
    pub project: Option<PathBuf>,
    /// Where the projects that may run are, the last allowed at the end.
    pub trusted: Vec<PathBuf>,
    /// The bookmarks of this person, each with the document it is in.
    pub marks: Vec<(u128, Mark)>,
}

/// Where they are kept, when there is a state folder.
pub fn file() -> Option<PathBuf> {
    let drafts = super::draft::directory()?;
    Some(drafts.parent()?.join("preferences.txt"))
}

/// The stored choices. Anything missing or unreadable is the default, and a
/// line that is not understood is left out rather than trusted.
pub fn read(file: &Path) -> Preferences {
    let Ok(bytes) = Disk.read(file, MAX_BYTES) else {
        return Preferences::default();
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return Preferences::default();
    };
    let mut lines = text.lines();
    if lines.next() != Some(HEAD) {
        return Preferences::default();
    }
    let mut held = Preferences::default();
    for line in lines {
        match line.split_once(' ') {
            Some(("contrast", "high")) => held.contrast = Contrast::High,
            Some(("jump-to-errors", "on")) => held.jump_to_errors = true,
            Some(("engine", path)) if !path.is_empty() => held.engine = Some(PathBuf::from(path)),
            Some(("project", path)) if !path.is_empty() => {
                held.project = Some(PathBuf::from(path));
            }
            Some(("trusted", path)) if !path.is_empty() => held.trusted.push(PathBuf::from(path)),
            Some(("bookmark", rest)) if held.marks.len() < MAX_MARKS => {
                held.marks.extend(mark(rest));
            }
            _ => {}
        }
    }
    held
}

const HERE: &str = "-";

fn mark(line: &str) -> Option<(u128, Mark)> {
    let mut words = line.splitn(6, ' ');
    let document = u128::from_str_radix(words.next()?, 16).ok()?;
    let graph = GraphId::new(words.next()?.parse().ok()?);
    let at = Position::new(words.next()?.parse().ok()?, words.next()?.parse().ok()?);
    let node = match words.next()? {
        HERE => None,
        node => Some(node.parse().ok()?),
    };
    let name = words.next().filter(|name| valid_graph_name(name))?.into();
    let mark = Mark {
        name,
        graph,
        node,
        at,
    };
    Some((document, mark))
}

fn hex(mut number: u128) -> String {
    let mut digits = Vec::new();
    while digits.is_empty() || number > 0 {
        digits.extend(char::from_digit((number % 16) as u32, 16));
        number /= 16;
    }
    digits.into_iter().rev().collect()
}

/// The one line a path is stored as, or why it cannot be.
fn stored(path: &Path) -> Result<&str, StoreError> {
    match path.to_str() {
        Some(text) if !text.contains(['\n', '\r']) => Ok(text),
        _ => Err(StoreError::InvalidPath),
    }
}

pub fn write(file: &Path, preferences: &Preferences) -> Result<(), StoreError> {
    let mut text = [HEAD, "\ncontrast "].concat();
    text.push_str(match preferences.contrast {
        Contrast::Standard => "standard",
        Contrast::High => "high",
    });
    text.push('\n');
    if preferences.jump_to_errors {
        text.push_str("jump-to-errors on\n");
    }
    let chosen = [
        ("engine ", &preferences.engine),
        ("project ", &preferences.project),
    ];
    let chosen = chosen
        .into_iter()
        .filter_map(|(name, path)| Some((name, path.as_ref()?)));
    let trusted = preferences.trusted.iter().map(|path| ("trusted ", path));
    for (name, path) in chosen.chain(trusted) {
        text.push_str(name);
        text.push_str(stored(path)?);
        text.push('\n');
    }
    for (document, mark) in &preferences.marks {
        let node = mark.node.map(|node| node.to_string());
        let words = [
            hex(*document),
            mark.graph.number().to_string(),
            mark.at.x().to_string(),
            mark.at.y().to_string(),
            node.map_or_else(|| String::from(HERE), String::from),
        ];
        text.push_str("bookmark ");
        text.push_str(&words.join(" "));
        text.push(' ');
        text.extend(mark.name.chars().map(|held| match held {
            '\n' | '\r' => ' ',
            other => other,
        }));
        text.push('\n');
    }
    let folder = file.parent().ok_or(StoreError::InvalidPath)?;
    std::fs::create_dir_all(folder).map_err(|error| disk::classify(&error))?;
    publish(&Disk, file, text.as_bytes(), Expect::Owned)
        .map(|_| ())
        .map_err(|failed| failed.error)
}
