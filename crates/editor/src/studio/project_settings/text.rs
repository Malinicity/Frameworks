//! The keys of `[application]` in the text of `project.godot`, read and written
//! with the builder's writer of settings, so that every other line stays as it
//! is.

use builder::{Setting, setting};
use std::io;

pub(super) const NAME: &str = "config/name";
pub(super) const MAIN_SCENE: &str = "run/main_scene";
const SECTION: &str = "application";

/// The scene `[application]` names as the main one, by path or unique id.
pub(in crate::studio) fn main_scene(settings: &str) -> Option<&str> {
    let value = setting(settings, SECTION, MAIN_SCENE)?;
    let scene = value.strip_prefix('"')?.strip_suffix('"')?;
    let named = |scheme| {
        let rest = scene.strip_prefix(scheme);
        rest.is_some_and(|rest: &str| !rest.is_empty())
    };
    ["res://", "uid://"].into_iter().any(named).then_some(scene)
}

/// `settings` with `key` of `[application]` written as `value`, or without it.
pub(super) fn with_entry(settings: &str, key: &str, value: Option<&str>) -> io::Result<String> {
    let change = Setting {
        section: SECTION,
        key,
        value,
    };
    builder::write_settings(settings, &[change])
}
