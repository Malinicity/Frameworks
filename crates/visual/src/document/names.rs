//! Stable textual names of catalog values. Display labels may change; these do not.

use crate::graph::{Kind, Pin, Target};

pub(super) const KINDS: [(Kind, &str); 16] = [
    (Kind::Damage, "damage"),
    (Kind::Health, "health"),
    (Kind::Subtract, "subtract"),
    (Kind::SetHealth, "set-health"),
    (Kind::Compare, "compare"),
    (Kind::Branch, "branch"),
    (Kind::Death, "death"),
    (Kind::Print, "print"),
    (Kind::Constant, "constant"),
    (Kind::Add, "add"),
    (Kind::Multiply, "multiply"),
    (Kind::Boolean, "boolean"),
    (Kind::Delay, "delay"),
    (Kind::Reroute, "reroute"),
    (Kind::Function, "function"),
    (Kind::Macro, "macro"),
];

pub(super) const PINS: [(Pin, &str); 15] = [
    (Pin::Enter, "enter"),
    (Pin::Next, "next"),
    (Pin::Amount, "amount"),
    (Pin::Value, "value"),
    (Pin::Left, "left"),
    (Pin::Right, "right"),
    (Pin::Result, "result"),
    (Pin::Condition, "condition"),
    (Pin::True, "true"),
    (Pin::False, "false"),
    (Pin::Message, "message"),
    (Pin::Seconds, "seconds"),
    (Pin::Completed, "completed"),
    (Pin::In, "in"),
    (Pin::Out, "out"),
];

pub(super) const TARGETS: [(Target, &str); 3] = [
    (Target::Character, "character"),
    (Target::Entity, "entity"),
    (Target::Global, "global"),
];

pub(super) fn name<T: Copy + PartialEq>(
    table: &[(T, &'static str)],
    value: T,
) -> Option<&'static str> {
    table
        .iter()
        .find(|(candidate, _)| *candidate == value)
        .map(|(_, name)| *name)
}

pub(super) fn value<T: Copy>(table: &[(T, &'static str)], name: &str) -> Option<T> {
    table
        .iter()
        .find(|(_, candidate)| *candidate == name)
        .map(|(value, _)| *value)
}
