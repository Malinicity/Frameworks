//! The images `project.godot` names under `[application]`: the icon of the game
//! and the picture shown while it starts. Each is a file of the project.

use super::text::{quoted, unquoted};
use super::write::{Setting, setting, write_settings};
use crate::{Json, paths};
use std::io;
use std::path::Path;

const SECTION: &str = "application";
const RES: &str = "res://";
/// The engine's key of the icon of the game.
pub const ICON_IMAGE: &str = "config/icon";
/// The engine's key of the picture shown while the game starts.
pub const BOOT_IMAGE: &str = "boot_splash/image";

/// Each image by the engine's own key, with the file types the engine offers
/// for it (the property hints of its `main.cpp`, Godot 4.8).
pub const APPLICATION_IMAGES: [(&str, &[&str]); 2] = [
    (
        ICON_IMAGE,
        &[
            "png", "bmp", "hdr", "jpg", "jpeg", "svg", "tga", "exr", "webp",
        ],
    ),
    (BOOT_IMAGE, &["png"]),
];

/// The images the file names, by key. One it does not name is the engine's own.
pub fn application_images(settings: &str) -> Vec<(String, Json)> {
    let held = APPLICATION_IMAGES.iter().filter_map(|(key, _)| {
        let value = unquoted(setting(settings, SECTION, key)?.trim())?;
        Some(((*key).to_owned(), Json::Text(value)))
    });
    held.collect()
}

/// Whether `asked` is a file of the project in `root` of one of the `kinds`.
fn is_file(root: &Path, asked: &str, kinds: &[&str]) -> bool {
    let Some(relative) = asked.strip_prefix(RES) else {
        return false;
    };
    let kind = relative.rsplit_once('.').map(|(_, kind)| kind);
    let known = kind.is_some_and(|kind| kinds.iter().any(|held| held.eq_ignore_ascii_case(kind)));
    // A path that leaves the project, or through a link, names no file of it.
    known && paths::contained(root, relative).is_ok_and(|path| path.is_file())
}

/// `settings` with each image of `changes` as asked, a file of the project in
/// `root`; null leaves it to the engine.
pub fn with_application_images(
    root: &Path,
    settings: &str,
    changes: &[(String, Json)],
) -> io::Result<String> {
    let refused = |why: &[&str]| io::Error::new(io::ErrorKind::InvalidInput, why.concat());
    let mut held = Vec::new();
    for (asked, value) in changes {
        let found = APPLICATION_IMAGES.iter().find(|(key, _)| key == asked);
        let Some((key, kinds)) = found else {
            let keys: Vec<&str> = APPLICATION_IMAGES.iter().map(|(key, _)| *key).collect();
            let keys = keys.join(", ");
            return Err(refused(&[asked, " is not an image of the game: ", &keys]));
        };
        let value = match value {
            Json::Null => None,
            Json::Text(path) if is_file(root, path, kinds) => Some(quoted(path)),
            _ => {
                let kinds = kinds.join(", ");
                return Err(refused(&[
                    key,
                    " takes the res:// path of a file of the project: ",
                    &kinds,
                ]));
            }
        };
        held.push((*key, value));
    }
    let asked: Vec<Setting<'_>> = held
        .iter()
        .map(|(key, value)| Setting {
            section: SECTION,
            key,
            value: value.as_deref(),
        })
        .collect();
    write_settings(settings, &asked)
}
