//! Files Godot imports, such as a picture, a sound or a model: what each is
//! for the engine, from the record it keeps beside them. And the videos, which
//! it plays as they are.

use super::files::{place, project_files};
use super::ingest::VIDEO;
use super::scenes::{Asset, Held, Origin, SceneNode};
use super::text::{Text, unquoted};
use crate::paths;
use std::io;
use std::path::{Path, PathBuf};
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
    let root = is_model.then(|| {
        // The import options may give the root another class than the default.
        let chosen = text
            .section("params")
            .and_then(|params| text.value(params, "nodes/root_type"))
            .and_then(unquoted)
            .filter(|class| !class.is_empty());
        SceneNode {
            path: String::from("."),
            held: Some(Held {
                class: match chosen {
                    Some(class) => class,
                    None => String::from("Node3D"),
                },
                script: None,
            }),
            origin: Origin::Here,
        }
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
        let held = record.with_extension("");
        // A record left by a file that was deleted outside Godot names nothing.
        if !held.is_file() {
            continue;
        }
        let file = place(root, &held);
        if let Some(source) = paths::read(&record, LARGEST)? {
            found.extend(asset(file, source));
        }
    }
    Ok(found)
}

/// The videos of the project in `root`. The engine keeps no record of one: the
/// identity it gave it is in the `.uid` file beside it, and there is none until
/// the engine has written that file.
pub fn videos(root: &Path, cancel: &AtomicBool) -> io::Result<Vec<Asset>> {
    let mut found = Vec::new();
    for file in project_files(root, &[VIDEO], cancel)? {
        let mut beside = file.clone().into_os_string();
        beside.push(".uid");
        let said = paths::read(Path::new(&beside), LARGEST)?;
        let said = said.and_then(|held| String::from_utf8(held).ok());
        let uid = said.filter(|held| held.starts_with("uid://"));
        found.push(Asset {
            path: place(root, &file),
            uid: uid.map_or_else(String::new, |held| held.trim_end().to_owned()),
            class: String::from("VideoStreamTheora"),
            nodes: Vec::new(),
        });
    }
    Ok(found)
}

/// A record whose invalid mark was taken off for one import.
struct Unmarked {
    record: PathBuf,
    marked: Vec<u8>,
    without: Vec<u8>,
}

/// The records Godot is asked to try again.
pub(super) struct Retried(Vec<Unmarked>);

impl Retried {
    /// Put the mark back in each record Godot did not write again, so that a
    /// file it never tried is not taken for imported.
    pub(super) fn restore(self, scratch: &Path) -> io::Result<()> {
        for held in self.0 {
            if paths::read(&held.record, LARGEST)?.as_deref() == Some(held.without.as_slice()) {
                paths::replace(
                    &held.record,
                    scratch,
                    Some(&held.without),
                    Some(&held.marked),
                )?;
            }
        }
        Ok(())
    }
}

/// `record` without the line that marks it invalid, when it has one.
fn without_mark(record: &str) -> Option<String> {
    let mut in_remap = false;
    let mut marked = false;
    let mut kept = String::with_capacity(record.len());
    for line in record.split_inclusive('\n') {
        let said = line.trim();
        if said.starts_with('[') {
            in_remap = said == "[remap]";
        }
        if in_remap && said == "valid=false" {
            marked = true;
        } else {
            kept.push_str(line);
        }
    }
    marked.then_some(kept)
}

/// Godot never tries again a file it recorded as invalid, even once the file is
/// repaired: without the mark it does, and writes it anew when it still fails.
/// A record that cannot be read is left for [`invalid_import`] to report.
pub(super) fn retry_invalid(
    root: &Path,
    scratch: &Path,
    cancel: &AtomicBool,
) -> io::Result<Retried> {
    let mut retried = Retried(Vec::new());
    for record in project_files(root, &["import"], cancel)? {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        if !record.with_extension("").try_exists()? {
            continue;
        }
        let Some(marked) = paths::read(&record, LARGEST)? else {
            continue;
        };
        let Some(without) = std::str::from_utf8(&marked).ok().and_then(without_mark) else {
            continue;
        };
        let without = without.into_bytes();
        paths::replace(&record, scratch, Some(&marked), Some(&without))?;
        retried.0.push(Unmarked {
            record,
            marked,
            without,
        });
    }
    Ok(retried)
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
