//! What a control shows besides its text: the texture of a `TextureRect` and
//! the values of a `ProgressBar`.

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
        let inside = self.path.strip_prefix("res://");
        let named = inside.is_some_and(|inside| {
            !inside.is_empty() && !inside.split(['/', '\\']).any(|part| part == "..")
        });
        let one_line = !self.path.chars().any(char::is_control);
        let known = self.uid.is_empty() || self.uid.starts_with("uid://") && is_short(&self.uid);
        named && one_line && known && self.path.chars().count() <= MAX_TEXT
    }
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
