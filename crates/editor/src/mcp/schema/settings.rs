//! The members of the changes to the settings of a project.

use super::{Kind, Param, needed, optional};

/// The capacities of the world of a game, each a number or null.
pub(super) const CAPACITIES: [Param; 10] = [
    optional("entities", Kind::Any),
    optional("tags", Kind::Any),
    optional("attributes", Kind::Any),
    optional("modifiers", Kind::Any),
    optional("effects", Kind::Any),
    optional("abilities", Kind::Any),
    optional("instances", Kind::Any),
    optional("tasks", Kind::Any),
    optional("commands", Kind::Any),
    optional("receipts", Kind::Any),
];

/// The sets of layers, each an object of layer numbers to a name or null.
pub(super) const LAYER_SETS: [Param; 7] = [
    optional("2d_physics", Kind::Any),
    optional("3d_physics", Kind::Any),
    optional("2d_render", Kind::Any),
    optional("3d_render", Kind::Any),
    optional("2d_navigation", Kind::Any),
    optional("3d_navigation", Kind::Any),
    optional("avoidance", Kind::Any),
];

/// A change to one input action.
pub(super) const ACTION: [Param; 4] = [
    needed("name", Kind::Text),
    optional("remove", Kind::Flag),
    optional("deadzone", Kind::Decimal),
    optional("events", Kind::Events),
];

/// One event of an action; which members it takes depends on `type`.
pub(super) const EVENT: [Param; 12] = [
    needed(
        "type",
        Kind::OneOf(&["key", "mouse", "joy_button", "joy_axis", "other"]),
    ),
    optional("key", Kind::Text),
    optional("physical", Kind::Flag),
    optional("button", Kind::Text),
    optional("axis", Kind::Text),
    optional("direction", Kind::Whole),
    optional("index", Kind::Count),
    optional("ctrl", Kind::Flag),
    optional("alt", Kind::Flag),
    optional("shift", Kind::Flag),
    optional("meta", Kind::Flag),
    optional("label", Kind::Text),
];
