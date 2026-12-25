//! Reading and making the acts of a beat from what the panel shows.

use super::Act;

impl Act {
    /// A quest event of an installed game names a row of the table of events as
    /// this number and the row.
    pub const FIRST_EVENT: u32 = 100;

    pub const fn word(self) -> &'static str {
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

    /// The table whose rows the key stands for, and the number of the first.
    /// An act on a number stands for no row.
    pub const fn reads(self) -> Option<(&'static str, u32)> {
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

    pub const fn key(self) -> u32 {
        match self {
            Self::SendEvent(key)
            | Self::AddTag(key)
            | Self::RemoveTag(key)
            | Self::StartQuest(key)
            | Self::QuestEvent(key)
            | Self::PlayCue(key)
            | Self::ActivateAbility(key)
            | Self::Count(key)
            | Self::SetNumber { key, .. }
            | Self::AddNumber { key, .. }
            | Self::GiveItem { key, .. }
            | Self::TakeItem { key, .. }
            | Self::Trade { key, .. } => key,
        }
    }

    /// How many, for the acts that move a number of things, or the value of one on a number.
    pub const fn count(self) -> Option<u32> {
        match self {
            Self::GiveItem { count, .. }
            | Self::TakeItem { count, .. }
            | Self::Trade { count, .. }
            | Self::SetNumber { count, .. }
            | Self::AddNumber { count, .. } => Some(count),
            _ => None,
        }
    }

    /// How many it moves; one for what moves nothing, so a change of kind keeps a sensible count.
    pub const fn amount(self) -> u32 {
        match self {
            Self::GiveItem { count, .. }
            | Self::TakeItem { count, .. }
            | Self::Trade { count, .. }
            | Self::SetNumber { count, .. }
            | Self::AddNumber { count, .. } => count,
            _ => 1,
        }
    }

    /// The same kind of act with another number and count.
    pub const fn with(self, key: u32, count: u32) -> Self {
        match self {
            Self::SendEvent(_) => Self::SendEvent(key),
            Self::AddTag(_) => Self::AddTag(key),
            Self::RemoveTag(_) => Self::RemoveTag(key),
            Self::StartQuest(_) => Self::StartQuest(key),
            Self::QuestEvent(_) => Self::QuestEvent(key),
            Self::PlayCue(_) => Self::PlayCue(key),
            Self::ActivateAbility(_) => Self::ActivateAbility(key),
            Self::Count(_) => Self::Count(key),
            Self::SetNumber { .. } => Self::SetNumber { key, count },
            Self::AddNumber { .. } => Self::AddNumber { key, count },
            Self::GiveItem { .. } => Self::GiveItem { key, count },
            Self::TakeItem { .. } => Self::TakeItem { key, count },
            Self::Trade { give, units, .. } => Self::Trade {
                key,
                count,
                give,
                units,
            },
        }
    }

    pub fn make(word: &str, key: u32, count: u32) -> Option<Self> {
        Some(match word {
            "send" => Self::SendEvent(key),
            "tag" => Self::AddTag(key),
            "untag" => Self::RemoveTag(key),
            "give" => Self::GiveItem { key, count },
            "take" => Self::TakeItem { key, count },
            "trade" => Self::Trade {
                key,
                count,
                give: 0,
                units: 1,
            },
            "start" => Self::StartQuest(key),
            "happen" => Self::QuestEvent(key),
            "cue" => Self::PlayCue(key),
            "ability" => Self::ActivateAbility(key),
            "count" => Self::Count(key),
            "set" => Self::SetNumber { key, count },
            "add" => Self::AddNumber { key, count },
            _ => return None,
        })
    }
}

impl Act {
    /// What a trade hands over: the item and how many units. None for any other act.
    pub const fn handed(self) -> Option<(u32, u32)> {
        match self {
            Self::Trade { give, units, .. } => Some((give, units)),
            _ => None,
        }
    }

    /// The same trade handing over another item and number of units.
    #[must_use]
    pub const fn handing(self, give: u32, units: u32) -> Self {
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
