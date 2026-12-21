//! Typed identities.

/// A dialogue: the number the compiler gave its graph.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct DialogueId(pub u32);

/// A suspension point of a dialogue.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct StateId(pub u32);

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SpeakerId(pub u16);

/// Someone in the conversation, as the game numbers them; the game maps it to an entity.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ActorId(pub u32);

/// A variable, in the scope that its variant says.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum VarId {
    /// Lives as long as the session.
    Session(u8),
    /// Lives in the player's saved memory.
    Persistent(u16),
}
