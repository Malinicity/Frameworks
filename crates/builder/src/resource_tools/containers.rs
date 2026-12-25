//! The binary models of a project, whose dependencies only the engine can tell. The run of a tool
//! is given where the resource the engine imported from each is, and answers with what that
//! resource names. A model that is not asked about, or not answered for, stays undetermined.
//! Only `.glb` is asked about: what Godot imports from `.fbx` or `.blend` is not known to name
//! the files their source reads.

use super::moves::Known;
use super::quote;
use super::scratch::{held_in, relative};
use crate::json::Json;
use crate::project::{Text, project_files, unquoted};
use crate::store::StoreError;
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// The choice that keeps every image of a model as a resource of its own, which is then listed.
const EXTRACTED: &str = "1";

fn spelled(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The imported resource of the model whose import record is `record`, when the record keeps what
/// the model names apart from it.
fn imported(record: String) -> Option<String> {
    let text = Text::read(record).ok()?;
    let params = text.section("params")?;
    if text.value(params, "gltf/embedded_image_handling")?.trim() != EXTRACTED {
        return None;
    }
    unquoted(text.value(text.section("remap")?, "path")?.trim())
}

/// The rows of the question: the name of a model, its file, the imported resource and the record
/// of the digests of both.
pub(super) fn asked(project: &Path, cancel: &AtomicBool) -> Result<String, StoreError> {
    let mut rows = Vec::new();
    for model in project_files(project, &["glb"], cancel)? {
        let mut record = model.clone().into_os_string();
        record.push(".import");
        // Without an import there is nothing to ask the engine about.
        let Ok(record) = std::fs::read_to_string(record) else {
            continue;
        };
        let Some(made) = imported(record) else {
            continue;
        };
        // The record is the project's: the engine is not sent outside it.
        let made = held_in(project, &relative(&made)?)?;
        let name = model
            .strip_prefix(project)
            .map_err(|_| StoreError::Refused("a model is outside the project"))?;
        let held = [
            ["res://", &spelled(name)].concat(),
            spelled(&model),
            spelled(&made),
            spelled(&made.with_extension("md5")),
        ];
        let held: Vec<String> = held.iter().map(|held| quote(held)).collect();
        rows.push(["[", &held.join(","), "]"].concat());
    }
    Ok(rows.join(","))
}

/// What the engine answered, by the name of each model inside the project.
pub(super) fn answered(held: &Json) -> Result<Known, StoreError> {
    let malformed = || StoreError::Refused("the answer of the tool is not well formed");
    let mut known = Known::new();
    for row in held.get("depends").map_or(&[][..], Json::list) {
        let [name, named] = row.list() else {
            return Err(malformed());
        };
        let name = name.text().and_then(|name| name.strip_prefix("res://"));
        let named = named
            .list()
            .iter()
            .map(|held| held.text().map(str::to_owned));
        let named: Option<Vec<String>> = named.collect();
        let (name, named) = name.zip(named).ok_or_else(malformed)?;
        known.insert(name.to_owned(), named);
    }
    Ok(known)
}
