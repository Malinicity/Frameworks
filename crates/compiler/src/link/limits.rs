//! The room of the one world of a game: what a project can choose of it, and
//! the source of the game that says it.

use crate::emit::{Generated, SourceFile};
use std::collections::BTreeMap;

/// The core's own figures, compiled here too: the tooling links no core.
#[path = "../../../gas_core/src/world/standard.rs"]
mod standard;

/// Where the room of the world is written, beside the content that takes it.
pub(super) const LIMITS: &str = "src/limits.rs";

/// One capacity of the world, a field of `gas_core::world::Limits`.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum WorldLimit {
    Entities,
    Tags,
    Attributes,
    Modifiers,
    Effects,
    Abilities,
    Instances,
    Tasks,
    Commands,
    Receipts,
}

impl WorldLimit {
    pub const ALL: [Self; 10] = [
        Self::Entities,
        Self::Tags,
        Self::Attributes,
        Self::Modifiers,
        Self::Effects,
        Self::Abilities,
        Self::Instances,
        Self::Tasks,
        Self::Commands,
        Self::Receipts,
    ];

    /// The name of the field of the core, which the settings of a project use too.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Entities => "entities",
            Self::Tags => "tags",
            Self::Attributes => "attributes",
            Self::Modifiers => "modifiers",
            Self::Effects => "effects",
            Self::Abilities => "abilities",
            Self::Instances => "instances",
            Self::Tasks => "tasks",
            Self::Commands => "commands",
            Self::Receipts => "receipts",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|limit| limit.name() == name)
    }

    /// What the core takes when a project says nothing.
    pub fn standard(self) -> u32 {
        match self {
            Self::Entities => standard::ENTITIES,
            Self::Tags => standard::TAGS,
            Self::Attributes => u32::from(standard::ATTRIBUTES),
            Self::Modifiers => u32::from(standard::MODIFIERS),
            Self::Effects => u32::from(standard::EFFECTS),
            Self::Abilities => u32::from(standard::ABILITIES),
            Self::Instances => u32::from(standard::INSTANCES),
            Self::Tasks => u32::from(standard::TASKS),
            Self::Commands => u32::from(standard::COMMANDS),
            Self::Receipts => u32::from(standard::RECEIPTS),
        }
    }

    /// The bytes a spawned entity takes whatever its capacities are.
    pub const ENTITY_BYTES: u64 = standard::ENTITY_BYTES;

    /// The bytes each unit of this capacity adds to a spawned entity, 0 for one that is only
    /// filled as it is used.
    pub const fn unit_bytes(self) -> u64 {
        match self {
            Self::Tags => standard::TAG_BYTES,
            Self::Attributes => standard::ATTRIBUTE_BYTES,
            Self::Modifiers => standard::MODIFIER_BYTES,
            Self::Effects => standard::EFFECT_BYTES,
            Self::Abilities => standard::ABILITY_BYTES,
            Self::Entities | Self::Instances | Self::Tasks | Self::Commands | Self::Receipts => 0,
        }
    }

    /// The most a project may ask for. The world sets its room aside when it is
    /// made, so each capacity is bounded; none is bounded below one.
    pub const fn ceiling(self) -> u32 {
        match self {
            Self::Entities => 65_536,
            Self::Tags | Self::Effects | Self::Tasks | Self::Receipts => 4096,
            Self::Attributes | Self::Abilities => 1024,
            Self::Modifiers => 16_384,
            Self::Instances => 64,
            Self::Commands => 65_535,
        }
    }
}

/// The capacities a project chose; every other one is the core's own.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WorldLimits {
    chosen: BTreeMap<WorldLimit, u32>,
}

impl WorldLimits {
    /// Choose `value` for `limit`. A value outside one to its ceiling is
    /// refused and nothing changes.
    #[must_use]
    pub fn set(&mut self, limit: WorldLimit, value: u32) -> bool {
        let fits = (1..=limit.ceiling()).contains(&value);
        if fits {
            self.chosen.insert(limit, value);
        }
        fits
    }

    /// Leave `limit` to the core.
    pub fn unset(&mut self, limit: WorldLimit) {
        self.chosen.remove(&limit);
    }

    pub fn chosen(&self, limit: WorldLimit) -> Option<u32> {
        self.chosen.get(&limit).copied()
    }

    /// The capacity the world is made with.
    pub fn of(&self, limit: WorldLimit) -> u32 {
        match self.chosen(limit) {
            Some(value) => value,
            None => limit.standard(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.chosen.is_empty()
    }
}

/// The source that states `limits`: only what was chosen is named, the rest is
/// the default of the core.
pub(super) fn source(limits: &WorldLimits) -> String {
    let mut body = String::from("gas_core::world::Limits::default()");
    if !limits.is_empty() {
        body = String::from("gas_core::world::Limits {\n");
        for (limit, value) in &limits.chosen {
            let line = ["        ", limit.name(), ": ", &value.to_string(), ",\n"];
            body.push_str(&line.concat());
        }
        if limits.chosen.len() < WorldLimit::ALL.len() {
            body.push_str("        ..gas_core::world::Limits::default()\n");
        }
        body.push_str("    }");
    }
    [
        "//! The room of the world, as the settings of the project ask for it.\n\n",
        "pub(crate) fn world() -> gas_core::world::Limits {\n    ",
        &body,
        "\n}\n",
    ]
    .concat()
}

pub(super) fn file(limits: &WorldLimits) -> SourceFile {
    SourceFile {
        path: String::from(LIMITS),
        text: source(limits),
    }
}

impl Generated {
    /// Whether the game has a world whose room can be chosen.
    pub fn has_world(&self) -> bool {
        self.files.iter().any(|file| file.path == LIMITS)
    }

    /// Make the world of the game with `limits`. A library without a world
    /// stays as it is.
    pub fn limit_world(&mut self, limits: &WorldLimits) {
        if let Some(held) = self.files.iter_mut().find(|held| held.path == LIMITS) {
            *held = file(limits);
        }
    }
}
