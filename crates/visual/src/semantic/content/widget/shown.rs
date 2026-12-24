//! What a control shows besides its text: the texture of a `TextureRect`, the
//! values of a `ProgressBar` and the theme any control may be given.

use super::is_short;
use crate::graph::{Float, MAX_TEXT};

/// A texture of the project, by where it is and by its identity, which a file
/// may not have. Whether the file is there is not the document's to say.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TextureFile {
    /// Empty, or `uid://…`.
    pub uid: Box<str>,
    /// `res://…`, never empty.
    pub path: Box<str>,
}

impl TextureFile {
    pub(super) fn is_sound(&self) -> bool {
        is_file(&self.uid, &self.path)
    }
}

/// A theme of the project that a control and what it holds are drawn with,
/// named as a texture is.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ThemeFile {
    /// Empty, or `uid://…`.
    pub uid: Box<str>,
    /// `res://…`, never empty.
    pub path: Box<str>,
}

impl ThemeFile {
    pub(super) fn is_sound(&self) -> bool {
        is_file(&self.uid, &self.path)
    }
}

/// Whether the two name a file inside the project.
fn is_file(uid: &str, path: &str) -> bool {
    let inside = path.strip_prefix("res://");
    let named = inside.is_some_and(|inside| {
        !inside.is_empty() && !inside.split(['/', '\\']).any(|part| part == "..")
    });
    let one_line = !path.chars().any(char::is_control);
    let known = uid.is_empty() || uid.starts_with("uid://") && is_short(uid);
    named && one_line && known && path.chars().count() <= MAX_TEXT
}

/// Where a bar starts and ends, and where it is. It starts as the engine's does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ValueRange {
    pub minimum: Float,
    pub maximum: Float,
    pub value: Float,
}

impl Default for ValueRange {
    fn default() -> Self {
        let mut held = Self {
            minimum: Float::ZERO,
            maximum: Float::ZERO,
            value: Float::ZERO,
        };
        if let Some(full) = Float::new(100.0) {
            held.maximum = full;
        }
        held
    }
}

impl ValueRange {
    /// Whether the value is between the two limits.
    pub(super) fn is_sound(self) -> bool {
        let limits = self.minimum.get()..=self.maximum.get();
        limits.contains(&self.value.get())
    }
}
