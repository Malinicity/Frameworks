//! What the resources of the preview's project say they use, asked of the engine. Nothing is
//! loaded: the list is read by the engine from the header of each file. A name that is only an
//! identity is answered with the file the engine knows by it.

use godot::classes::{ResourceLoader, ResourceUid};
use godot::prelude::*;

const IDENTITY: &str = "uid://";

fn known(uid: &str) -> Option<String> {
    let ids = ResourceUid::singleton();
    let id = ids.text_to_id(uid);
    ids.has_id(id).then(|| ids.get_id_path(id).to_string())
}

fn row(uid: &str, path: &str) -> Variant {
    varray![uid, path].to_variant()
}

/// A row of identity and path for each file `name` uses, as the engine lists it:
/// `path`, `uid::::path` or `uid::type::path`.
fn used(name: &str, rows: &mut VarArray) {
    for held in ResourceLoader::singleton()
        .get_dependencies(name)
        .as_slice()
    {
        let held = held.to_string();
        let parts: Vec<&str> = held.split("::").collect();
        let (Some(&first), Some(&last)) = (parts.first(), parts.last()) else {
            continue;
        };
        let uid = if first.starts_with(IDENTITY) {
            first
        } else {
            ""
        };
        let path = if last.is_empty() { first } else { last };
        if path.starts_with(IDENTITY) {
            if let Some(found) = known(path) {
                rows.push(&row(path, &found));
            }
        } else if path.contains("://") {
            rows.push(&row(uid, path));
        } else {
            // One written from the folder of the file that uses it.
            let folder = GString::from(name).get_base_dir();
            let whole = folder.path_join(path).simplify_path().to_string();
            rows.push(&row(uid, &whole));
        }
    }
}

pub(super) fn answer(names: &[String]) -> VarDictionary {
    let mut rows = VarArray::new();
    for name in names {
        if name.starts_with(IDENTITY) {
            if let Some(found) = known(name) {
                rows.push(&row(name, &found));
            }
        } else {
            used(name, &mut rows);
        }
    }
    let mut answer = VarDictionary::new();
    answer.set("dependencies", &rows.to_variant());
    answer
}
