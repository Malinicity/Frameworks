//! What a world is made with when its game says nothing, and what one entity of it sets
//! aside when it is spawned. The core reads this file, and so does the tooling that shows
//! and writes these numbers: it imports nothing, so that both compile it.

pub const ENTITIES: u32 = 256;
/// Different tags one entity holds.
pub const TAGS: u32 = 128;
pub const ATTRIBUTES: u16 = 64;
pub const MODIFIERS: u16 = 512;
pub const EFFECTS: u16 = 256;
pub const ABILITIES: u16 = 128;
pub const INSTANCES: u16 = 4;
pub const TASKS: u16 = 64;
pub const COMMANDS: u16 = 1024;
pub const RECEIPTS: u16 = 64;

/// The bytes a spawned entity takes whatever its capacities are.
pub const ENTITY_BYTES: u64 = 1_132;
/// The bytes each unit of a capacity adds to a spawned entity. The capacities with no figure
/// here are only filled as they are used.
pub const TAG_BYTES: u64 = 80;
pub const ATTRIBUTE_BYTES: u64 = 236;
pub const MODIFIER_BYTES: u64 = 24;
pub const EFFECT_BYTES: u64 = 226;
pub const ABILITY_BYTES: u64 = 196;
