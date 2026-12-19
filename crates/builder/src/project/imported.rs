//! Files Godot imports, such as a picture, a sound or a model: what each is
//! for the engine, from the record it keeps beside them.

use super::files::{place, project_files};
use super::scenes::{Asset, Held, SceneNode};
use super::text::{Text, unquoted};
use crate::paths;
use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;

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
