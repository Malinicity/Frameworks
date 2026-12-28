//! The translation table of the words a build knows, `dialogue_lines.csv` in the project folder,
//! in the form Godot imports: the key they are asked by, then one column for each language. It
//! holds the lines of the dialogues and the words of the quests. A build
//! brings its keys and source words up to date and leaves every translation as it was; the
//! project settings list the translations Godot makes of it.

use super::table::Table;
use super::text::{listed, quoted};
use super::write::{Setting, setting, write_settings};
use crate::paths;
use std::collections::BTreeSet;
use std::io;
use std::path::Path;
use visual::graph::Literal;
use visual::semantic::{Content, Dialogue, Symbols};

/// The table, at the root of the project.
pub const DIALOGUE_LINES: &str = "dialogue_lines.csv";
const LIMIT: u64 = 16 << 20;
const PROJECT: &str = "project.godot";
const SECTION: &str = "internationalization";
const KEY: &str = "locale/translations";
const MADE: (&str, &str) = ("res://dialogue_lines.", ".translation");
const QUEST_WORDS: [(&str, &str); 3] = [
    ("Quest", "Title"),
    ("Quest", "Description"),
    ("Objective", "Text"),
];

fn unusable(why: &str) -> io::Error {
    let why = [DIALOGUE_LINES, " was left as it is: ", why].concat();
    io::Error::new(io::ErrorKind::InvalidData, why)
}

/// Every line the dialogues of a document say, and the titles, descriptions and objective texts
/// of its quests, each as the key its translation is asked by and its source words.
fn said(symbols: &Symbols) -> Vec<(String, String)> {
    let dialogues = symbols.contents.iter().filter_map(Content::dialogue);
    let mut found: Vec<(String, String)> = dialogues.flat_map(Dialogue::lines).collect();
    for (kind, column) in QUEST_WORDS {
        // The game asks for these by the string itself.
        let words = cells(symbols, kind, column).filter(|words| !words.is_empty());
        found.extend(words.map(|words| (words.to_owned(), words.to_owned())));
    }
    found
}

/// What each row of the tables of the structure `kind` says in `column`, its own words or
/// those of the structure; nothing for a table made without that column.
fn cells<'a>(symbols: &'a Symbols, kind: &str, column: &str) -> impl Iterator<Item = &'a str> {
    let tables = symbols.contents.iter().filter_map(Content::table);
    let held = tables
        .filter(|table| table.source.is_here())
        .filter_map(move |table| {
            let structure = symbols.structure(table.of)?;
            let port = structure.fields.iter().find(|port| *port.name == *column);
            (*structure.name == *kind).then_some((port?, &table.rows))
        });
    held.flat_map(|(port, rows)| {
        rows.iter().filter_map(move |row| match row.cell(port) {
            Literal::Text(words) => Some(&**words),
            _ => None,
        })
    })
}

/// Brings the table of the project in `root` up to date with the lines of `symbols`, and lists
/// its translations in the project settings. Does nothing for a folder that is no Godot
/// project, or one with nothing to translate and no table.
pub fn write_dialogue_lines<'a>(
    root: &Path,
    symbols: impl IntoIterator<Item = &'a Symbols>,
) -> io::Result<()> {
    let project = root.join(PROJECT);
    let Some(settings) = paths::read(&project, LIMIT)? else {
        return Ok(());
    };
    let lines: Vec<(String, String)> = symbols.into_iter().flat_map(said).collect();
    let path = root.join(DIALOGUE_LINES);
    let before = paths::read(&path, LIMIT)?;
    if before.is_none() && lines.is_empty() {
        return Ok(());
    }
    let mut table = match &before {
        Some(bytes) => {
            let text = std::str::from_utf8(bytes).map_err(|_| unusable("it is not UTF-8"))?;
            Table::read(text).ok_or_else(|| unusable("a quoted field does not end"))?
        }
        None => Table::new(["keys", "en"]),
    };
    let locales = table.locales();
    let Some(&(source, _)) = locales.first() else {
        return Err(unusable(
            "its first line does not name a language after the keys, separated by commas",
        ));
    };
    let locales: Vec<String> = locales
        .into_iter()
        .map(|(_, name)| name.replace('-', "_"))
        .collect();
    let mut seen = BTreeSet::new();
    let mut changed = before.is_none();
    for (key, words) in lines {
        if seen.insert(key.clone()) {
            // Godot reads backslash escapes in a translation, not in its key.
            changed |= table.put(&key, source, &words.replace('\\', "\\\\"));
        }
    }
    if changed {
        let written = table.written();
        paths::replace(&path, root, before.as_deref(), Some(written.as_bytes()))?;
    }
    register(root, &project, &settings, &locales)
}

/// Lists the translation of each language in the project settings; the other entries stay.
fn register(root: &Path, project: &Path, before: &[u8], locales: &[String]) -> io::Result<()> {
    let refused = |why| io::Error::new(io::ErrorKind::InvalidData, why);
    let text = std::str::from_utf8(before).map_err(|_| refused("project.godot is not UTF-8"))?;
    let held = match setting(text, SECTION, KEY) {
        Some(value) => listed(value)
            .ok_or_else(|| refused("the translations listed in project.godot cannot be read"))?,
        None => Vec::new(),
    };
    let wanted: Vec<String> = locales
        .iter()
        .map(|locale| [MADE.0, locale, MADE.1].concat())
        .collect();
    let gone = |path: &String| {
        path.starts_with(MADE.0) && path.ends_with(MADE.1) && !wanted.contains(path)
    };
    let mut listed: Vec<String> = held.iter().filter(|path| !gone(path)).cloned().collect();
    let added: Vec<String> = wanted
        .iter()
        .filter(|path| !listed.contains(path))
        .cloned()
        .collect();
    listed.extend(added);
    if listed == held {
        return Ok(());
    }
    let entries: Vec<String> = listed.iter().map(|path| quoted(path)).collect();
    let value = ["PackedStringArray(", &entries.join(", "), ")"].concat();
    let value = Setting {
        section: SECTION,
        key: KEY,
        value: (!listed.is_empty()).then_some(value.as_str()),
    };
    let made = write_settings(text, &[value])?;
    paths::replace(project, root, Some(before), Some(made.as_bytes()))
}
