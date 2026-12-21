//! Reading and making the acts of a beat from what the panel shows.

use super::Act;

impl Act {
    pub const fn word(self) -> &'static str {
        match self {
            Self::SendEvent(_) => "send",
            Self::AddTag(_) => "tag",
            Self::RemoveTag(_) => "untag",
            Self::GiveItem { .. } => "give",
            Self::TakeItem { .. } => "take",
            Self::StartQuest(_) => "start",
            Self::QuestEvent(_) => "happen",
            Self::PlayCue(_) => "cue",
            Self::ActivateAbility(_) => "ability",
            Self::Count(_) => "count",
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
            | Self::GiveItem { key, .. }
            | Self::TakeItem { key, .. } => key,
        }
    }

    /// How many, for the acts that move a number of things.
    pub const fn count(self) -> Option<u32> {
        match self {
            Self::GiveItem { count, .. } | Self::TakeItem { count, .. } => Some(count),
            _ => None,
        }
    }

    /// How many it moves; one for what moves nothing, so a change of kind keeps a sensible count.
    pub const fn amount(self) -> u32 {
        match self {
            Self::GiveItem { count, .. } | Self::TakeItem { count, .. } => count,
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
            Self::GiveItem { .. } => Self::GiveItem { key, count },
            Self::TakeItem { .. } => Self::TakeItem { key, count },
        }
    }

    pub fn make(word: &str, key: u32, count: u32) -> Option<Self> {
        Some(match word {
            "send" => Self::SendEvent(key),
            "tag" => Self::AddTag(key),
            "untag" => Self::RemoveTag(key),
            "give" => Self::GiveItem { key, count },
            "take" => Self::TakeItem { key, count },
            "start" => Self::StartQuest(key),
            "happen" => Self::QuestEvent(key),
            "cue" => Self::PlayCue(key),
            "ability" => Self::ActivateAbility(key),
            "count" => Self::Count(key),
            _ => return None,
        })
    }
}
