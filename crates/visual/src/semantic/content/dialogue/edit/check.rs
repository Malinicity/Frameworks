//! How a condition is named, shown as fields and made from what an editor types.

use super::{Check, Field, MAX_NUMBERS, NUMBER, Part, STATES, choice, field, whole};

/// The part of a condition that is changed.
#[derive(Clone, Copy)]
pub(in crate::semantic::content) enum Slot {
    Word,
    Key,
    Value,
}

impl Check {
    pub const fn word(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Item { .. } => "item",
            Self::Quest { .. } => "quest",
            Self::Attribute { .. } => "attribute",
            Self::Tag { .. } => "tag",
            Self::Number { .. } => "number",
        }
    }

    /// The table whose rows its number stands for, and the number of the first.
    pub const fn reads(self) -> Option<(&'static str, u32)> {
        match self {
            Self::Always | Self::Number { .. } => None,
            Self::Item { .. } => Some(("Item", 0)),
            Self::Quest { .. } => Some(("Quest", 0)),
            Self::Attribute { .. } => Some(("Attribute", 1)),
            Self::Tag { .. } => Some(("Tag", 0)),
        }
    }

    /// The number it reads, and the one it compares with.
    pub const fn pair(self) -> (u32, u32) {
        match self {
            Self::Always => (0, 0),
            Self::Quest { key, state } => (key, state as u32),
            Self::Item { key, at_least }
            | Self::Attribute { key, at_least }
            | Self::Number { key, at_least } => (key, at_least),
            Self::Tag { key } => (key, 0),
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
            "tag" if value == 0 => Self::Tag { key },
            "number" => Self::Number {
                key,
                at_least: value,
            },
            _ => return None,
        })
    }

    /// Its fields: what it reads, by which number, and what it compares with.
    pub(super) fn fields(
        self,
        label: &'static str,
        [word, key, value]: [Part; 3],
        choices: &'static [&'static str],
    ) -> Vec<Field> {
        let mut fields = vec![choice(word, label, self.word(), choices)];
        if self == Self::Always {
            return fields;
        }
        let (number, compared) = self.pair();
        let named = if matches!(self, Self::Number { .. }) {
            "Slot"
        } else {
            "Number"
        };
        fields.push(field(key, named, number));
        match self {
            Self::Quest { .. } => {
                let named = usize::try_from(compared)
                    .ok()
                    .and_then(|state| STATES.get(state))
                    .copied();
                let now = match named {
                    Some(name) => name.to_string(),
                    None => compared.to_string(),
                };
                fields.push(choice(value, "State", &now, &STATES));
            }
            // A tag is held or not: there is nothing to compare with.
            Self::Tag { .. } => {}
            _ => fields.push(field(value, "At least", compared)),
        }
        fields
    }
}

pub(in crate::semantic::content) fn change(
    check: Check,
    slot: Slot,
    text: &str,
) -> Result<Check, &'static str> {
    let (key, value) = check.pair();
    let (word, key, value) = match slot {
        // Attributes count from one, so none is the one a new condition starts at.
        Slot::Word if text == "attribute" => (text, key.max(1), value),
        Slot::Word if text == "tag" => (text, key, 0),
        Slot::Word => (text, key, value),
        Slot::Key => (check.word(), whole(text)?, value),
        Slot::Value => (check.word(), key, value_of(check, text)?),
    };
    if word == "attribute" && key == 0 {
        return Err("Attributes count from 1");
    }
    if word == "number" && key >= MAX_NUMBERS {
        return Err("A conversation has slots 0 to 9");
    }
    Check::make(word, key, value).ok_or("Choose one of the conditions")
}

/// What a condition compares with: a quest state may be said by its name.
fn value_of(check: Check, text: &str) -> Result<u32, &'static str> {
    if matches!(check, Check::Quest { .. })
        && let Some(at) = STATES.iter().position(|name| *name == text.trim())
    {
        return u32::try_from(at).map_err(|_| NUMBER);
    }
    whole(text)
}
