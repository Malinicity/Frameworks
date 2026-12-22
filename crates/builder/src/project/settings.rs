//! What `project.godot` and `export_presets.cfg` say, read as data.

use super::adopt::numbered;
use super::text::{Entry, Text, listed, unquoted};
use crate::paths;
use std::io;
use std::path::Path;

/// The largest settings file that is read.
const LARGEST: u64 = 16 << 20;
/// The only platform games are exported for.
const PLATFORM: &str = "Windows Desktop";

/// A way to export the project, as Godot keeps it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Preset {
    pub name: String,
    /// Where it was last exported to, from the project. It may be empty.
    pub output: String,
    /// The templates it names itself, the debug one first. Each may be empty.
    pub templates: [String; 2],
    /// What else it packs and what it leaves out, as patterns separated by commas.
    pub include_filter: String,
    pub exclude_filter: String,
}

pub(super) fn read(path: &Path) -> io::Result<Option<Text>> {
    let Some(bytes) = paths::read(path, LARGEST)? else {
        return Ok(None);
    };
    let wrong = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why);
    let text = String::from_utf8(bytes).map_err(|_| wrong("not text"))?;
    let text = Text::read(text)
        .map_err(|broken| wrong(&["line ", &broken.0.to_string(), " cannot be read"].concat()))?;
    Ok(Some(text))
}

/// The name and the engine version that the settings of `root` declare, read
/// without looking at anything else of the project.
pub fn summary(root: &Path) -> io::Result<(Option<String>, Option<String>)> {
    let Some(text) = read(&root.join("project.godot"))? else {
        return Ok((None, None));
    };
    let application = text.section("application");
    let said = |key| application.and_then(|section| text.value(section, key));
    let name = said("config/name").and_then(unquoted);
    let features = said("config/features").and_then(listed);
    let version = features.into_iter().flatten().find(|held| numbered(held));
    Ok((name.filter(|name| !name.trim().is_empty()), version))
}

/// The input actions the project in `root` declares.
pub fn actions(root: &Path) -> io::Result<Vec<String>> {
    let Some(text) = read(&root.join("project.godot"))? else {
        return Ok(Vec::new());
    };
    Ok(actions_from(&text))
}

/// The name an entry of the settings goes by, which Godot quotes when it has to.
pub(super) fn key_of(text: &Text, entry: &Entry) -> String {
    let name = text.at(&entry.key);
    match unquoted(name) {
        Some(name) => name,
        None => String::from(name),
    }
}

pub(super) fn actions_from(text: &Text) -> Vec<String> {
    let held = text.section("input").into_iter();
    let entries = held.flat_map(|section| &section.entries);
    entries.map(|entry| key_of(text, entry)).collect()
}

/// The presets that export a game for this system, as their author left them.
pub fn presets(root: &Path) -> io::Result<Vec<Preset>> {
    let Some(text) = read(&root.join("export_presets.cfg"))? else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    for section in &text.sections {
        let tag = text.tag(section);
        let is_preset = tag.strip_prefix("preset.");
        if !is_preset.is_some_and(|rest| rest.bytes().all(|byte| byte.is_ascii_digit())) {
            continue;
        }
        let said = |key: &str| text.value(section, key).and_then(unquoted);
        if said("platform").as_deref() != Some(PLATFORM) {
            continue;
        }
        let options = text.section(&[tag, ".options"].concat());
        let template = |key: &str| {
            let held = options.and_then(|options| unquoted(text.value(options, key)?));
            held.into_iter().collect()
        };
        found.push(Preset {
            name: said("name").into_iter().collect(),
            output: said("export_path").into_iter().collect(),
            templates: ["custom_template/debug", "custom_template/release"].map(template),
            include_filter: said("include_filter").into_iter().collect(),
            exclude_filter: said("exclude_filter").into_iter().collect(),
        });
    }
    Ok(found)
}
