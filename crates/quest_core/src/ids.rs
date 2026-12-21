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

/// Names a number the game keeps up to date (an item count, a tag count).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct LevelKey(pub u32);

/// What a quest pays on turn-in; the game owns the table it points into.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct RewardId(pub u32);
