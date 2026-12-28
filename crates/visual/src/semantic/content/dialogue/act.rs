//! Reading and making the acts of a beat from what the panel shows.

use super::{Act, RowRef};
use crate::semantic::content::carried;

impl Act {
    /// A quest event of an installed game names a row of the table of events, counted
    /// from this number; the events below it are the game's own.
    pub const FIRST_EVENT: u32 = 100;

    pub const fn word(&self) -> &'static str {
        match self {
            Self::SendEvent(_) => "send",
            Self::AddTag(_) => "tag",
            Self::RemoveTag(_) => "untag",
            Self::GiveItem { .. } => "give",
            Self::TakeItem { .. } => "take",
            Self::Trade { .. } => "trade",
            Self::StartQuest(_) => "start",
            Self::QuestEvent(_) => "happen",
            Self::PlayCue(_) => "cue",
            Self::ActivateAbility(_) => "ability",
            Self::Count(_) => "count",
            Self::SetNumber { .. } => "set",
            Self::AddNumber { .. } => "add",
        }
    }

    /// The table whose rows the key names, and the number of the first. An act on a number
    /// names no row.
    pub const fn reads(&self) -> Option<(&'static str, u32)> {
        match self {
            Self::SendEvent(_) | Self::AddTag(_) | Self::RemoveTag(_) | Self::PlayCue(_) => {
                Some(("Tag", 0))
            }
            Self::ActivateAbility(_) => Some(("Ability", 0)),
            Self::GiveItem { .. } | Self::TakeItem { .. } | Self::Trade { .. } => Some(("Item", 0)),
            Self::StartQuest(_) => Some(("Quest", 0)),
            Self::QuestEvent(_) => Some(("Event", Self::FIRST_EVENT)),
            Self::Count(_) | Self::SetNumber { .. } | Self::AddNumber { .. } => None,
        }
    }

    /// The row it names; none for an act on a number.
    pub const fn row(&self) -> Option<&RowRef> {
        match self {
            Self::SendEvent(key)
            | Self::AddTag(key)
            | Self::RemoveTag(key)
            | Self::StartQuest(key)
            | Self::QuestEvent(key)
            | Self::PlayCue(key)
            | Self::ActivateAbility(key)
            | Self::GiveItem { key, .. }
            | Self::TakeItem { key, .. }
            | Self::Trade { key, .. } => Some(key),
            Self::Count(_) | Self::SetNumber { .. } | Self::AddNumber { .. } => None,
        }
    }

    pub(in crate::semantic::content) const fn row_mut(&mut self) -> Option<&mut RowRef> {
        match self {
            Self::SendEvent(key)
            | Self::AddTag(key)
            | Self::RemoveTag(key)
            | Self::StartQuest(key)
            | Self::QuestEvent(key)
            | Self::PlayCue(key)
            | Self::ActivateAbility(key)
            | Self::GiveItem { key, .. }
            | Self::TakeItem { key, .. }
            | Self::Trade { key, .. } => Some(key),
            Self::Count(_) | Self::SetNumber { .. } | Self::AddNumber { .. } => None,
        }
    }

    /// What its key holds: the row, or the slot of the number it changes.
    pub fn key(&self) -> RowRef {
        match self {
            Self::Count(slot) | Self::SetNumber { key: slot, .. } => RowRef::Number(*slot),
            Self::AddNumber { key: slot, .. } => RowRef::Number(*slot),
            _ => self.row().map_or(RowRef::Number(0), Clone::clone),
        }
    }

    /// How many, for the acts that move a number of things, or the value of one on a number.
    pub const fn count(&self) -> Option<u32> {
        match self {
            Self::GiveItem { count, .. }
            | Self::TakeItem { count, .. }
            | Self::Trade { count, .. }
            | Self::SetNumber { count, .. }
            | Self::AddNumber { count, .. } => Some(*count),
            _ => None,
        }
    }

    /// How many it moves; one for what moves nothing, so a change of kind keeps a sensible count.
    pub const fn amount(&self) -> u32 {
        match self.count() {
            Some(count) => count,
            None => 1,
        }
    }

    /// The same kind of act with another key and count. None for a name where the key is
    /// the slot of a number.
    pub fn with(&self, key: RowRef, count: u32) -> Option<Self> {
        let made = Self::make(self.word(), key, count)?;
        Some(match self.handed() {
            Some((give, units)) => made.handing(give.clone(), units),
            None => made,
        })
    }

    /// The act of `word`. None for no such word, and for a name where the key is the slot
    /// of a number.
    pub fn make(word: &str, key: RowRef, count: u32) -> Option<Self> {
        let slot = key.number();
        Some(match word {
            "send" => Self::SendEvent(key),
            "tag" => Self::AddTag(key),
            "untag" => Self::RemoveTag(key),
            "give" => Self::GiveItem { key, count },
            "take" => Self::TakeItem { key, count },
            "trade" => Self::Trade {
                key,
                count,
                give: RowRef::Number(0),
                units: 1,
            },
            "start" => Self::StartQuest(key),
            "happen" => Self::QuestEvent(key),
            "cue" => Self::PlayCue(key),
            "ability" => Self::ActivateAbility(key),
            "count" => Self::Count(slot?),
            "set" => Self::SetNumber { key: slot?, count },
            "add" => Self::AddNumber { key: slot?, count },
            _ => return None,
        })
    }

    /// The same as another kind of act: the row it names stays where the new kind reads
    /// the same table, and gives way to the first of the other one.
    pub fn rekind(&self, word: &str) -> Option<Self> {
        let to = Self::make(word, RowRef::Number(0), 1)?.reads();
        let key = carried(self.key(), self.reads(), to);
        Self::make(word, key, self.amount().max(1))
    }
}

impl Act {
    /// What a trade hands over: the item and how many units. None for any other act.
    pub const fn handed(&self) -> Option<(&RowRef, u32)> {
        match self {
            Self::Trade { give, units, .. } => Some((give, *units)),
            _ => None,
        }
    }

    pub(in crate::semantic::content) const fn given_mut(&mut self) -> Option<&mut RowRef> {
        match self {
            Self::Trade { give, .. } => Some(give),
            _ => None,
        }
    }

    /// The same trade handing over another item and number of units.
    #[must_use]
    pub fn handing(self, give: RowRef, units: u32) -> Self {
        match self {
            Self::Trade { key, count, .. } => Self::Trade {
                key,
                count,
                give,
                units,
            },
            other => other,
        }
    }
}
