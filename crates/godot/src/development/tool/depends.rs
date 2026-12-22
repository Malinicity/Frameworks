//! What the resources imported from binary models name, asked of the engine. Nothing is loaded:
//! the list of what a resource refers to is read from its header. A model whose import is not of
//! the file as it is now is left out, so the application takes it as undetermined.

use godot::classes::{FileAccess, ResourceLoader};
use godot::prelude::*;

/// Whether the record of the import holds the digests of both files as they are.
fn current(source: &str, imported: &str, record: &str) -> bool {
    if !FileAccess::file_exists(record) {
        return false;
    }
    let held = FileAccess::get_file_as_string(record).to_string();
    let says = |key: &str, path: &str| {
        let sum = FileAccess::get_md5(path).to_string();
        let line = [key, "=\"", &sum, "\""].concat();
        !sum.is_empty() && held.lines().any(|held| held.trim() == line)
    };
    says("source_md5", source) && says("dest_md5", imported)
}

/// Of each row of name, model, imported resource and record that can be told, the name and what
/// the imported resource names.
pub(super) fn named(rows: &VarArray) -> VarArray {
    let mut answered = VarArray::new();
    for row in rows.iter_shared() {
        let Ok(row) = row.try_to::<VarArray>() else {
            continue;
        };
        let at = |index: usize| row.get(index).map(|value| value.stringify().to_string());
        let (Some(name), Some(source), Some(imported), Some(record)) = (at(0), at(1), at(2), at(3))
        else {
            continue;
        };
        if !current(&source, &imported, &record) {
            continue;
        }
        let listed: VarArray = ResourceLoader::singleton()
            .get_dependencies(&imported)
            .as_slice()
            .iter()
            .map(|held| held.to_variant())
            .collect();
        answered.push(&varray![name.as_str(), &listed].to_variant());
    }
    answered
}
