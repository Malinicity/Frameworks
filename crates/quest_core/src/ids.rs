//! Typed identities.

/// A quest: the row number of the quest table.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct QuestId(pub u32);

/// An objective inside a quest.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ObjectiveId(pub u8);

/// Most objectives one quest may have.
pub const MAX_OBJECTIVES: usize = 16;

/// Names a kind of event; the game maps its own events (a gameplay tag, a
/// dialogue line, a place) to keys.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct EventKey(pub u32);

impl EventKey {
    /// Whether the key is one of the game's own events, named by a row and not by a tag.
    #[must_use]
    pub const fn is_local(self) -> bool {
        self.0 >= 0x8000_0000
    }

    /// The row of a local key.
    #[must_use]
    pub const fn row(self) -> u32 {
        self.0 & 0x7fff_ffff
    }
}

/// Names a number the game keeps up to date (an item count, a tag count).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct LevelKey(pub u32);

/// What a quest pays on turn-in; the game owns the table it points into.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct RewardId(pub u32);
