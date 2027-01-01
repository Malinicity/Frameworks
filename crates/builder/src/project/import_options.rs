//! How a file of the project is imported: the `[params]` of the record the engine keeps beside
//! it, as its Import dock shows them, and importing it again with other ones.

use super::import::import;
use super::model_files::recorded_pictures;
use super::text::{Text, quoted, unquoted};
use crate::json::Json;
use crate::paths;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// The largest record that is read.
const LARGEST: u64 = 1 << 20;
/// Where the engine keeps what it imports.
const CACHE: &str = "res://.godot/imported/";
/// The options whose whole numbers mean something, with what each one means.
const CHOICES: [(&str, &[&str]); 1] = [(
    "gltf/embedded_image_handling",
    &[
        "discard_textures",
        "extract_textures",
        "embed_as_basis_universal",
        "embed_uncompressed",
    ],
)];

/// One option: its name, what it holds as the record writes it, and the names of its numbers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImportOption {
    pub name: String,
    pub value: String,
    pub choices: &'static [&'static str],
}

/// What the record of a file says.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImportRecord {
    pub importer: String,
    /// The record as it was read.
    pub bytes: Vec<u8>,
    pub options: Vec<ImportOption>,
    /// The pictures beside the file that are named after it and that its import recorded it
    /// depends on: those the engine extracted from it.
    pub extracted: Vec<String>,
}

fn refused(why: &[&str]) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why.concat())
}

/// The file `asked` names in the project, and the record beside it.
pub(super) fn record_of(root: &Path, asked: &str) -> io::Result<(PathBuf, PathBuf)> {
    let relative = asked.trim_start_matches("res://");
    let file = paths::contained(root, relative)?;
    if !file.is_file() {
        let why = [asked, " is not a file of the project"].concat();
        return Err(io::Error::new(io::ErrorKind::NotFound, why));
    }
    let mut record = file.clone().into_os_string();
    record.push(".import");
    Ok((file, PathBuf::from(record)))
}

fn read(record: &Path) -> io::Result<Option<(Vec<u8>, Text)>> {
    let Some(bytes) = paths::read(record, LARGEST)? else {
        return Ok(None);
    };
    let text = String::from_utf8(bytes.clone()).ok();
    let text = text.and_then(|held| Text::read(held).ok());
    let text = text.ok_or_else(|| refused(&["The import record is not readable"]))?;
    Ok(Some((bytes, text)))
}

fn extracted(root: &Path, asked: &str) -> io::Result<Vec<String>> {
    let model = asked.trim_start_matches("res://");
    let (folder, file) = model.split_at(model.rfind('/').map_or(0, |at| at + 1));
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let stem = [stem, "_"].concat();
    let mut found = Vec::new();
    for picture in recorded_pictures(root, model)? {
        let beside = picture.strip_prefix(folder);
        let own = beside.is_some_and(|name| !name.contains('/') && name.starts_with(&stem));
        if own && paths::contained(root, &picture)?.is_file() {
            found.push(["res://", &picture].concat());
        }
    }
    found.sort();
    Ok(found)
}

/// The options the record `text` holds.
fn options_in(text: &Text) -> Vec<ImportOption> {
    let entries = text.section("params").map(|held| &held.entries);
    let options = entries.into_iter().flatten().map(|entry| {
        let name = text.at(&entry.key).to_owned();
        let choices = CHOICES.iter().find(|(held, _)| *held == name);
        ImportOption {
            value: text.at(&entry.value).to_owned(),
            choices: choices.map_or(&[][..], |(_, held)| *held),
            name,
        }
    });
    options.collect()
}

/// The options of the record `bytes`, as one that is not written yet holds them.
pub fn record_options(bytes: &[u8]) -> io::Result<Vec<ImportOption>> {
    let source = String::from_utf8(bytes.to_vec()).ok();
    let text = source.and_then(|held| Text::read(held).ok());
    let text = text.ok_or_else(|| refused(&["The import record is not readable"]))?;
    Ok(options_in(&text))
}

/// What the record of the file `asked` says, or nothing when it was never imported.
pub fn import_record(root: &Path, asked: &str) -> io::Result<Option<ImportRecord>> {
    let (_, record) = record_of(root, asked)?;
    let Some((bytes, text)) = read(&record)? else {
        return Ok(None);
    };
    let remap = text.section("remap");
    let importer = remap.and_then(|held| text.value(held, "importer"));
    let importer: String = importer.and_then(unquoted).into_iter().collect();
    Ok(Some(ImportRecord {
        importer,
        options: options_in(&text),
        extracted: extracted(root, asked)?,
        bytes,
    }))
}

/// `asked` as the record writes a value of the kind it holds in `before`.
fn literal(name: &str, before: &str, asked: &Json) -> io::Result<String> {
    let wrong = |wanted: &str| refused(&["The option ", name, " takes ", wanted]);
    if matches!(before, "true" | "false") {
        return match asked {
            Json::Bool(held) => Ok(held.to_string()),
            _ => Err(wrong("true or false")),
        };
    }
    if before.starts_with('"') {
        return match asked {
            Json::Text(held) => Ok(quoted(held)),
            _ => Err(wrong("a text")),
        };
    }
    if before.parse::<i64>().is_ok() {
        let number = match asked {
            Json::Number(held) => held.parse::<i64>().ok(),
            _ => None,
        };
        let number = number.ok_or_else(|| wrong("a whole number"))?;
        let choices = CHOICES.iter().find(|(held, _)| *held == name);
        if let Some((_, choices)) = choices
            && !usize::try_from(number).is_ok_and(|held| held < choices.len())
        {
            let most = (choices.len() - 1).to_string();
            return Err(wrong(&["a whole number from 0 to ", &most].concat()));
        }
        return Ok(number.to_string());
    }
    if before.parse::<f64>().is_ok() {
        let Json::Number(held) = asked else {
            return Err(wrong("a number"));
        };
        let whole = held.parse::<i64>().is_ok();
        return Ok([&**held, if whole { ".0" } else { "" }].concat());
    }
    Err(refused(&[
        "The option ",
        name,
        " does not hold a plain value: change it in the Godot editor",
    ]))
}

/// The record `held` with `changes` in it. Nothing is written.
pub fn with_import_options(held: &ImportRecord, changes: &[(String, Json)]) -> io::Result<Vec<u8>> {
    let source = String::from_utf8(held.bytes.clone()).ok();
    let text = source.and_then(|held| Text::read(held).ok());
    let text = text.ok_or_else(|| refused(&["The import record is not readable"]))?;
    let params = text.section("params");
    let params = params.ok_or_else(|| refused(&["The file has no import options"]))?;
    let mut edits = Vec::new();
    for (name, asked) in changes {
        let span = text.span(params, name);
        let span = span.ok_or_else(|| refused(&["The file has no import option ", name]))?;
        let value = literal(name, text.at(&span), asked)?;
        edits.push((span, value));
    }
    Ok(text.edited(edits).into_bytes())
}

/// The files of the cache a record says were made of its source.
fn made(record: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(record);
    let listed = text.lines().find(|line| line.starts_with("dest_files="));
    let listed = listed.into_iter().flat_map(|line| line.split('"'));
    listed
        .filter(|held| held.starts_with(CACHE))
        .map(str::to_owned)
        .collect()
}

/// Write `after` as the record of `asked` and have `engine` import the file again. The engine
/// does so for a source whose imported files are gone, so those go first. A failure puts the
/// record back.
pub fn reimport(
    engine: &Path,
    root: &Path,
    asked: &str,
    (before, after): (&[u8], &[u8]),
    cancel: &AtomicBool,
) -> io::Result<()> {
    let (_, record) = record_of(root, asked)?;
    let scratch = paths::descend(root, ".godot")?;
    paths::replace(&record, &scratch, Some(before), Some(after))?;
    let done = forget(root, after).and_then(|()| import(engine, root, cancel));
    if let Err(why) = done {
        let now = paths::read(&record, LARGEST)?;
        paths::replace(&record, &scratch, now.as_deref(), Some(before))?;
        forget(root, before)?;
        return Err(why);
    }
    Ok(())
}

pub(super) fn forget(root: &Path, record: &[u8]) -> io::Result<()> {
    for file in made(record) {
        let relative = file.trim_start_matches("res://");
        let path = paths::contained(root, relative)?;
        if path.is_file() {
            std::fs::remove_file(path)?;
        }
    }
    Ok(())
}
