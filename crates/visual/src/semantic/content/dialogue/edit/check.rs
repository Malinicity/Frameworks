//! How a condition is named and made from the words an editor shows.

use super::Check;

impl Check {
    pub const fn word(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Item { .. } => "item",
            Self::Quest { .. } => "quest",
            Self::Attribute { .. } => "attribute",
        }
    }

    /// The table whose rows its number stands for, and the number of the first.
    pub const fn reads(self) -> Option<(&'static str, u32)> {
        match self {
            Self::Always => None,
            Self::Item { .. } => Some(("Item", 0)),
            Self::Quest { .. } => Some(("Quest", 0)),
            Self::Attribute { .. } => Some(("Attribute", 1)),
        }
    }

    /// The number it reads, and the one it compares with.
    pub const fn pair(self) -> (u32, u32) {
        match self {
            Self::Always => (0, 0),
            Self::Quest { key, state } => (key, state as u32),
            Self::Item { key, at_least } | Self::Attribute { key, at_least } => (key, at_least),
        }
    }

    pub fn make(word: &str, key: u32, value: u32) -> Option<Self> {
        Some(match word {
            "always" => Self::Always,
            "item" => Self::Item {
                key,
                at_least: value,
            },
            "quest" => Self::Quest {
                key,
                state: u8::try_from(value).ok()?,
            },
            "attribute" => Self::Attribute {
                key,
                at_least: value,
            },
            _ => return None,
        })
    }
}
