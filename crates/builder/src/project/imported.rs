//! Files Godot imports, such as a picture, a sound or a model: what each is
//! for the engine, from the record it keeps beside them.

use super::files::{place, project_files};
use super::scenes::{Asset, Held, SceneNode};
use super::text::{Text, unquoted};
use crate::paths;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// The largest record that is read.
const LARGEST: u64 = 1 << 20;

/// What the record in `source` says of the file at `path`. One of another
/// form is of no use to who chooses a resource, and is left out.
fn asset(path: String, source: Vec<u8>) -> Option<Asset> {
    let text = Text::read(String::from_utf8(source).ok()?).ok()?;
    let remap = text.section("remap")?;
    let said = |key: &str| text.value(remap, key).and_then(unquoted);
    let is_model = said("importer").as_deref() == Some("scene");
    let root = is_model.then(|| SceneNode {
        path: String::from("."),
        held: Some(Held {
            class: String::from("Node3D"),
            script: None,
        }),
    });
    Some(Asset {
        path,
        uid: said("uid").into_iter().collect(),
        class: said("type")?,
        nodes: root.into_iter().collect(),
    })
}

/// The files of the project in `root` that Godot imports.
pub fn imported(root: &Path, cancel: &AtomicBool) -> io::Result<Vec<Asset>> {
    let mut found = Vec::new();
    for record in project_files(root, &["import"], cancel)? {
        let file = place(root, &record.with_extension(""));
        if let Some(source) = paths::read(&record, LARGEST)? {
            found.extend(asset(file, source));
        }
    }
    Ok(found)
}

/// The first file whose import Godot recorded as invalid, if any: Godot ends
/// well after an import that failed for one file, and only this record says so.
pub(super) fn invalid_import(root: &Path, cancel: &AtomicBool) -> io::Result<Option<String>> {
    for record in project_files(root, &["import"], cancel)? {
        if cancel.load(Ordering::Acquire) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Import stopped"));
        }
        let source = record.with_extension("");
        if !source.try_exists()? {
            continue;
        }
        let Some(bytes) = paths::read(&record, LARGEST)? else {
            return Ok(Some(place(root, &source)));
        };
        let unreadable = || io::Error::new(io::ErrorKind::InvalidData, place(root, &record));
        let raw = String::from_utf8(bytes).map_err(|_| unreadable())?;
        let text = Text::read(raw).map_err(|_| unreadable())?;
        if let Some(remap) = text.section("remap")
            && text.value(remap, "valid").map(str::trim) == Some("false")
        {
            return Ok(Some(place(root, &source)));
        }
    }
    Ok(None)
}
