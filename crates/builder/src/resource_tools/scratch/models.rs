//! The pictures a model needs beside it. The resource the engine imports from a model names them,
//! and it is not text: they are told by what the engine recorded and by the model itself.

use super::{ends_in, held_in};
use crate::paths;
use crate::project::{named, recorded_pictures};
use crate::store::StoreError;
use std::path::Path;

const MODELS: [&str; 3] = [".fbx", ".glb", ".gltf"];

/// The pictures of the model `name` of the project that are there, as `a/b`: those its import
/// recorded that it depends on, and those its text names by a path.
pub(super) fn pictures(
    project: &Path,
    name: &str,
    bytes: &[u8],
) -> Result<Vec<String>, StoreError> {
    if !ends_in(name, &MODELS) {
        return Ok(Vec::new());
    }
    let folder = name.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut found = recorded_pictures(project, name)?;
    let uris = named(bytes, "images");
    found.extend(uris.iter().filter_map(|uri| reached(folder, uri)));
    found.sort();
    found.dedup();
    let mut there = Vec::new();
    for picture in found {
        if paths::present(&held_in(project, &picture)?)? {
            there.push(picture);
        }
    }
    Ok(there)
}

/// `uri` from `folder`, when it stays in the project.
fn reached(folder: &str, uri: &str) -> Option<String> {
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in uri.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part if part.contains(['\\', ':']) => return None,
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}
