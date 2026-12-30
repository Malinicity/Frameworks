//! An engine that is not an editor saves a scene or a resource without the ids of the files it
//! uses. They are put back, from the file as it was or, for one it did not use yet, from that one.

use super::scratch;
use crate::paths;
use crate::project::{LARGEST_SCENE, Text, unquoted};
use std::collections::BTreeMap;
use std::path::Path;

/// The most of a record beside a file that is read.
const RECORD: u64 = 32 << 20;

fn read(path: &Path, most: u64) -> Option<String> {
    let bytes = paths::read(path, most).ok()??;
    String::from_utf8(bytes).ok()
}

/// The id a file of the project is known by: of a scene or a resource, in its header; of an
/// imported file, in its record; of any other, beside it.
fn own(project: &Path, place: &str) -> Option<String> {
    let file = scratch::held_in(project, &scratch::relative(place).ok()?).ok()?;
    let beside = |end: &str| {
        let mut name = file.clone().into_os_string();
        name.push(end);
        read(Path::new(&name), RECORD)
    };
    if place.ends_with(".tscn") || place.ends_with(".tres") {
        let text = Text::read(read(&file, LARGEST_SCENE)?).ok()?;
        let mut headers = text.sections.iter();
        let header = headers.find(|held| matches!(text.tag(held), "gd_scene" | "gd_resource"))?;
        return text.named(header, "uid");
    }
    if let Some(record) = beside(".import") {
        let text = Text::read(record).ok()?;
        return unquoted(text.value(text.section("remap")?, "uid")?);
    }
    beside(".uid").map(|held| held.trim().to_owned())
}

/// `after` with the id of every file it uses.
pub(super) fn kept(project: &Path, before: &[u8], after: Vec<u8>) -> Vec<u8> {
    let parsed = |bytes: &[u8]| {
        let text = String::from_utf8(bytes.to_vec()).ok()?;
        Text::read(text).ok()
    };
    let (Some(was), Some(now)) = (parsed(before), parsed(&after)) else {
        return after;
    };
    let used = |text: &Text| {
        let sections = text.sections.iter();
        sections
            .filter(|held| text.tag(held) == "ext_resource")
            .cloned()
            .collect::<Vec<_>>()
    };
    let known: BTreeMap<String, String> = used(&was)
        .iter()
        .filter_map(|held| was.named(held, "path").zip(was.named(held, "uid")))
        .collect();
    let mut edits = Vec::new();
    for section in used(&now) {
        if now.attribute(&section, "uid").is_some() {
            continue;
        }
        let (Some(place), Some(path)) =
            (now.named(&section, "path"), now.attribute(&section, "path"))
        else {
            continue;
        };
        let id = known.get(&place).cloned();
        let id = id.or_else(|| own(project, &place));
        if let Some(id) = id.filter(|held| held.starts_with("uid://") && !held.contains('"')) {
            let at = path.key.start;
            edits.push((at..at, ["uid=\"", &id, "\" "].concat()));
        }
    }
    if edits.is_empty() {
        return after;
    }
    now.edited(edits).into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_of_a_used_scene_is_put_back_however_large_it_is() -> std::io::Result<()> {
        let root = std::env::temp_dir().join("frameworks-uids-large");
        std::fs::create_dir_all(&root)?;
        let large = [
            "[gd_scene format=3 uid=\"uid://large\"]\n\n[sub_resource type=\"Image\" id=\"1\"]\ndata = \"",
            &"A".repeat(40 << 20),
            "\"\n\n[node name=\"Large\" type=\"Node2D\"]\n",
        ];
        std::fs::write(root.join("large.tscn"), large.concat())?;
        let after = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://large.tscn\" id=\"1\"]\n";
        let written = kept(&root, b"[gd_scene format=3]\n", after.into());
        std::fs::remove_dir_all(&root)?;
        let expected = after.replace("path=", "uid=\"uid://large\" path=");
        assert_eq!(String::from_utf8_lossy(&written), expected);
        Ok(())
    }
}
