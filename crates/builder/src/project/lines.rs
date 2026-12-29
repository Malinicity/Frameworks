//! What a build used to leave in a project for translations: the table
//! `dialogue_lines.csv` and, in the project settings, the translations Godot made of it.
//! Translations are compiled into the game library now.

use super::text::{listed, quoted};
use super::write::{Setting, setting, write_settings};
use crate::paths;
use std::io;
use std::path::Path;

/// The table, at the root of the project.
pub const DIALOGUE_LINES: &str = "dialogue_lines.csv";
const LIMIT: u64 = 16 << 20;
const PROJECT: &str = "project.godot";
const SECTION: &str = "internationalization";
const KEY: &str = "locale/translations";
const MADE: (&str, &str) = ("res://dialogue_lines.", ".translation");

/// Takes out of the settings of the project in `root` the translations made of the table,
/// keeping the others, and says whether the table is still there. No file of the author is
/// deleted. Does nothing for a folder that is no Godot project.
pub fn retire_dialogue_lines(root: &Path) -> io::Result<bool> {
    let project = root.join(PROJECT);
    let Some(before) = paths::read(&project, LIMIT)? else {
        return Ok(false);
    };
    let left = root.join(DIALOGUE_LINES).try_exists()?;
    let refused = |why| io::Error::new(io::ErrorKind::InvalidData, why);
    let text = std::str::from_utf8(&before).map_err(|_| refused("project.godot is not UTF-8"))?;
    let Some(value) = setting(text, SECTION, KEY) else {
        return Ok(left);
    };
    // A list that names none of them is left alone, whether or not it can be read.
    if !value.contains(MADE.0) {
        return Ok(left);
    }
    let mut held = listed(value)
        .ok_or_else(|| refused("the translations listed in project.godot cannot be read"))?;
    held.retain(|path| !(path.starts_with(MADE.0) && path.ends_with(MADE.1)));
    let entries: Vec<String> = held.iter().map(|path| quoted(path)).collect();
    let value = ["PackedStringArray(", &entries.join(", "), ")"].concat();
    let value = Setting {
        section: SECTION,
        key: KEY,
        value: (!held.is_empty()).then_some(value.as_str()),
    };
    let made = write_settings(text, &[value])?;
    paths::replace(&project, root, Some(&before), Some(made.as_bytes()))?;
    Ok(left)
}
