//! What a file imported for the first time takes: Godot's Import Defaults of the project. The
//! pictures of a model stay inside what is imported from it, as Unity's embedded materials and
//! Unreal's packages keep them, so no file appears beside the model. What a project already
//! says is left as it is, and so is every record there is.

use super::text::quoted;
use super::write::{Setting, setting, write_settings};
use crate::paths;
use std::io;
use std::path::Path;

/// The options of the model importers that say where their pictures go.
const KEYS: [&str; 2] = [
    "gltf/embedded_image_handling",
    "fbx/embedded_image_handling",
];
/// Godot's "Embed as Uncompressed": inside the imported scene, as the model holds them.
const EMBED: &str = "3";
/// The largest `project.godot` that is read.
const LARGEST: u64 = 1 << 22;

/// `source`, a `project.godot`, with models embedding their pictures by default; `None` when it
/// already says what they do.
fn embedding(source: &str) -> io::Result<Option<String>> {
    let held = setting(source, "importer_defaults", "scene").map_or("{}", str::trim);
    let body = held
        .strip_prefix('{')
        .and_then(|held| held.strip_suffix('}'));
    let Some(body) = body.map(str::trim) else {
        let why = "importer_defaults/scene of project.godot is not a dictionary";
        return Err(io::Error::new(io::ErrorKind::InvalidData, why));
    };
    let missing: Vec<String> = KEYS
        .iter()
        .map(|key| quoted(key))
        .filter(|key| !body.contains(key))
        .map(|key| [&key, ": ", EMBED].concat())
        .collect();
    if missing.is_empty() {
        return Ok(None);
    }
    let held = (!body.is_empty()).then(|| body.to_owned());
    let entries: Vec<String> = held.into_iter().chain(missing).collect();
    let value = ["{\n", &entries.join(",\n"), "\n}"].concat();
    let scene = Setting {
        section: "importer_defaults",
        key: "scene",
        value: Some(&value),
    };
    write_settings(source, &[scene]).map(Some)
}

/// Have the project in `root` embed by default, before the engine imports it. `scratch` is where
/// the new `project.godot` is made before it takes the place of the old one.
pub(super) fn embed_by_default(root: &Path, scratch: &Path) -> io::Result<()> {
    let path = root.join("project.godot");
    let Some(before) = paths::read(&path, LARGEST)? else {
        return Ok(());
    };
    let Ok(source) = std::str::from_utf8(&before) else {
        return Ok(());
    };
    match embedding(source)? {
        Some(after) => paths::replace(&path, scratch, Some(&before), Some(after.as_bytes())),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::{embedding, setting};
    use std::io;

    #[test]
    fn a_project_that_says_nothing_embeds_and_what_it_says_stays() -> io::Result<()> {
        let bare = "config_version=5\n\n[application]\n\nconfig/name=\"A\"\n";
        let made = embedding(bare)?.ok_or_else(|| io::Error::other("nothing written"))?;
        let held = setting(&made, "importer_defaults", "scene").map_or("", |held| held);
        assert!(
            held.contains("\"gltf/embedded_image_handling\": 3"),
            "{made}"
        );
        assert!(
            held.contains("\"fbx/embedded_image_handling\": 3"),
            "{made}"
        );
        assert_eq!(embedding(&made)?, None);
        let own = "config_version=5\n\n[importer_defaults]\n\nscene={\n\"animation/fps\": 60,\n\"gltf/embedded_image_handling\": 1\n}\n";
        let made = embedding(own)?.ok_or_else(|| io::Error::other("nothing written"))?;
        assert!(made.contains("\"animation/fps\": 60"), "{made}");
        assert!(
            made.contains("\"gltf/embedded_image_handling\": 1"),
            "{made}"
        );
        assert!(
            !made.contains("\"gltf/embedded_image_handling\": 3"),
            "{made}"
        );
        assert!(
            made.contains("\"fbx/embedded_image_handling\": 3"),
            "{made}"
        );
        Ok(())
    }
}
