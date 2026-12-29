//! How a condition is named, shown as fields and made from what an editor types.

use super::{Check, Field, MAX_NUMBERS, NUMBER, Part, QUEST_ASKS, RowRef, choice, field, whole};
use crate::semantic::content::carried;

/// The part of a condition that is changed.
#[derive(Clone, Copy)]
pub(in crate::semantic::content) enum Slot {
    Word,
    Key,
    Value,
}

impl Check {
    pub const fn word(&self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Item { .. } => "item",
            Self::Quest { .. } => "quest",
            Self::Attribute { .. } => "attribute",
            Self::Tag { .. } => "tag",
            Self::Number { .. } => "number",
        }
    }

    /// The table whose rows its key names, and the number of the first.
    pub const fn reads(&self) -> Option<(&'static str, u32)> {
        match self {
            Self::Always | Self::Number { .. } => None,
            Self::Item { .. } => Some(("Item", 0)),
            Self::Quest { .. } => Some(("Quest", 0)),
            Self::Attribute { .. } => Some(("Attribute", 1)),
            Self::Tag { .. } => Some(("Tag", 0)),
        }
    }

    /// The row it asks about; none for no condition and for a number of the conversation.
    pub const fn row(&self) -> Option<&RowRef> {
        match self {
            Self::Item { key, .. }
            | Self::Quest { key, .. }
            | Self::Attribute { key, .. }
            | Self::Tag { key } => Some(key),
            Self::Always | Self::Number { .. } => None,
        }
    }

    pub(in crate::semantic::content) const fn row_mut(&mut self) -> Option<&mut RowRef> {
        match self {
            Self::Item { key, .. }
            | Self::Quest { key, .. }
            | Self::Attribute { key, .. }
            | Self::Tag { key } => Some(key),
            Self::Always | Self::Number { .. } => None,
        }
    }

    /// What its key holds, and the number it compares with.
    pub fn pair(&self) -> (RowRef, u32) {
        match self {
            Self::Always => (RowRef::Number(0), 0),
            Self::Quest { key, state } => (key.clone(), u32::from(*state)),
            Self::Item { key, at_least } | Self::Attribute { key, at_least } => {
                (key.clone(), *at_least)
            }
            Self::Number { key, at_least } => (RowRef::Number(*key), *at_least),
            Self::Tag { key } => (key.clone(), 0),
        }
    }

    /// The condition of `word`. None for no such word, and for a name where the key is the
    /// slot of a number.
    pub fn make(word: &str, key: RowRef, value: u32) -> Option<Self> {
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
                key: key.number()?,
                at_least: value,
            },
            _ => return None,
        })
    }

    /// Its fields: what it reads, by which key, and what it compares with.
    pub(super) fn fields(
        &self,
        label: &'static str,
        [word, key, value]: [Part; 3],
        choices: &'static [&'static str],
    ) -> Vec<Field> {
        let mut fields = vec![choice(word, label, self.word(), choices)];
        if *self == Self::Always {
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
                    .and_then(|state| QUEST_ASKS.get(state))
                    .copied();
                let now = match named {
                    Some(name) => name.to_string(),
                    None => compared.to_string(),
                };
                fields.push(choice(value, "State", &now, &QUEST_ASKS));
            }
            // A tag is held or not: there is nothing to compare with.
            Self::Tag { .. } => {}
            _ => fields.push(field(value, "At least", compared)),
        }
        fields
    }
}

pub(in crate::semantic::content) fn change(
    check: &Check,
    slot: Slot,
    text: &str,
) -> Result<Check, &'static str> {
    let (key, value) = check.pair();
    let (word, key, value) = match slot {
        Slot::Word => {
            let made = Check::make(text, RowRef::Number(0), 0);
            let to = made.as_ref().and_then(Check::reads);
            let key = carried(key, check.reads(), to);
            // Attributes count from one, so none is the one a new condition starts at.
            let key = match key {
                RowRef::Number(0) if text == "attribute" => RowRef::Number(1),
                key => key,
            };
            let value = if text == "tag" { 0 } else { value };
            (text, key, value)
        }
        Slot::Key => (check.word(), RowRef::Number(whole(text)?), value),
        Slot::Value => (check.word(), key, value_of(check, text)?),
    };
    if word == "attribute" && key == RowRef::Number(0) {
        return Err("Attributes count from 1");
    }
    if word == "number" && key.number().is_none_or(|slot| slot >= MAX_NUMBERS) {
        return Err("A conversation has slots 0 to 9");
    }
    Check::make(word, key, value).ok_or("Choose one of the conditions")
}

/// Change one condition of a list.
pub(super) fn change_at(
    checks: &mut [Check],
    row: u8,
    slot: Slot,
    text: &str,
) -> Result<(), &'static str> {
    let check = checks
        .get_mut(usize::from(row))
        .ok_or("No such condition")?;
    *check = change(check, slot, text)?;
    Ok(())
}

/// What a condition compares with: a quest state may be said by its name.
fn value_of(check: &Check, text: &str) -> Result<u32, &'static str> {
    if matches!(check, Check::Quest { .. })
        && let Some(at) = QUEST_ASKS.iter().position(|name| *name == text.trim())
    {
        return u32::try_from(at).map_err(|_| NUMBER);
    }
    whole(text)
}
