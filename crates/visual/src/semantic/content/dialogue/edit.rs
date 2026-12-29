//! What an editor shows of a beat as fields, and how a field that was typed
//! changes it. The rules live here so every surface edits alike.

use super::markup::unkeyed;
use super::{
    Act, Beat, Check, Dialogue, MAX_ASKED, MAX_BEATS, MAX_NUMBERS, MAX_OFFERS, MAX_WAIT,
    MAX_WEIGHT, Offer, RowRef, Then,
};
use crate::graph::SymbolId;

mod check;
mod offer;
mod shape;
mod trade;

use check::change_at;
pub(in crate::semantic::content) use check::{Slot, change};

/// A part of a beat that is edited by itself.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Part {
    Speaker,
    Text,
    Into,
    Act,
    Key,
    /// The dialogue a call runs, by the number of its identity; empty for none.
    Target,
    Count,
    /// The item a trade hands over, by its number.
    GiveKey,
    /// How many of it a trade hands over.
    GiveUnits,
    Millis,
    /// Where a beat leads; for a branch, where it leads when its condition holds.
    Then,
    /// The condition of a branch at this place, the number it reads and what it
    /// compares with.
    If(u8),
    IfKey(u8),
    IfValue(u8),
    /// Where a branch leads when one of its conditions does not hold.
    Else,
    /// The name a line is asked by in a translation; empty for none.
    LineKey,
    /// The weight of the way at this place of a random point, and where it leads.
    Weight(u8),
    Way(u8),
    /// A part of the answer at this place of an offer.
    Answer(u8, Answer),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Answer {
    LineKey,
    Text,
    Disabled,
    /// A condition to be shown, by its place among them.
    Shown(u8),
    ShownKey(u8),
    ShownValue(u8),
    /// A condition to be taken, by its place among them.
    Usable(u8),
    UsableKey(u8),
    UsableValue(u8),
    Then,
}

/// A list of conditions of a beat.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gate {
    /// What a branch asks.
    Branch,
    /// What the answer at this place asks to be shown.
    Shown(u8),
    /// What the answer at this place asks to be taken.
    Usable(u8),
}

impl Part {
    /// The list and the place of the condition this is a part of.
    pub const fn condition(self) -> Option<(Gate, u8)> {
        match self {
            Self::If(row) | Self::IfKey(row) | Self::IfValue(row) => Some((Gate::Branch, row)),
            Self::Answer(
                at,
                Answer::Shown(row) | Answer::ShownKey(row) | Answer::ShownValue(row),
            ) => Some((Gate::Shown(at), row)),
            Self::Answer(
                at,
                Answer::Usable(row) | Answer::UsableKey(row) | Answer::UsableValue(row),
            ) => Some((Gate::Usable(at), row)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Field {
    pub part: Part,
    pub label: &'static str,
    pub value: String,
    /// The only words it takes, when it is a choice.
    pub choices: &'static [&'static str],
}

pub const ACTS: [&str; 13] = [
    "send", "tag", "untag", "give", "take", "trade", "start", "happen", "cue", "ability", "count",
    "set", "add",
];
/// What a state of a tree may also need; a tree asks tags under its own field.
pub const CHECKS: [&str; 4] = ["always", "item", "quest", "attribute"];
/// What an answer of a dialogue may ask.
const ANSWER_CHECKS: [&str; 6] = ["always", "item", "quest", "attribute", "tag", "number"];
/// What a branch asks: always is no condition to branch on.
const CONDITIONS: [&str; 5] = ["item", "quest", "attribute", "tag", "number"];
/// The states of a quest, in the order the quest log numbers them.
pub const STATES: [&str; 6] = [
    "locked",
    "available",
    "active",
    "completed",
    "failed",
    "abandoned",
];
const NUMBER: &str = "Write a whole number, zero or more";
const WHERE: &str = "Write the number of a beat, or end";
const NAMED: &str = "A line's name is up to 64 letters, digits, '_', '.' or '-'";
/// What a dialogue asks of a quest: a state, or that it is ready to be turned in.
const QUEST_ASKS: [&str; 7] = {
    let [locked, available, active, completed, failed, abandoned] = STATES;
    [
        locked, available, active, completed, failed, abandoned, "ready",
    ]
};

fn field(part: Part, label: &'static str, value: impl ToString) -> Field {
    Field {
        part,
        label,
        value: value.to_string(),
        choices: &[],
    }
}

fn choice(part: Part, label: &'static str, value: &str, choices: &'static [&'static str]) -> Field {
    let value = value.into();
    Field {
        part,
        label,
        value,
        choices,
    }
}

pub(in crate::semantic::content) fn whole<T: std::str::FromStr>(
    text: &str,
) -> Result<T, &'static str> {
    text.trim().parse().map_err(|_| NUMBER)
}

/// An act on a number of the conversation names one of its slots.
fn slotted(act: Act) -> Result<Act, &'static str> {
    match act {
        Act::SetNumber { key, .. } | Act::AddNumber { key, .. } if key >= MAX_NUMBERS => {
            Err("A conversation has slots 0 to 9")
        }
        _ => Ok(act),
    }
}

impl Then {
    fn said(self) -> String {
        match self {
            Self::Beat(at) => at.to_string(),
            Self::End => "end".into(),
        }
    }

    fn typed(text: &str) -> Result<Self, &'static str> {
        match text.trim() {
            "end" => Ok(Self::End),
            at => at.parse().map(Self::Beat).map_err(|_| WHERE),
        }
    }
}

impl Beat {
    pub fn fields(&self) -> Vec<Field> {
        match self {
            Self::Say {
                speaker,
                text,
                then,
            } => vec![
                field(Part::Speaker, "Speaker", speaker),
                field(Part::Text, "Text", unkeyed(text).0),
                field(Part::LineKey, "Key", unkeyed(text).1),
                field(Part::Then, "Then", then.said()),
            ],
            Self::Ask { into, then } => vec![
                field(Part::Into, "Keeps in", into),
                field(Part::Then, "Then", then.said()),
            ],
            Self::Event { key, then } => vec![
                field(Part::Key, "Event key", key),
                field(Part::Then, "Then", then.said()),
            ],
            Self::Call { dialogue, then } => vec![
                field(
                    Part::Target,
                    "Dialogue",
                    dialogue.map_or_else(String::new, |id| id.number().to_string()),
                ),
                field(Part::Then, "Then", then.said()),
            ],
            Self::Wait { millis, then } => vec![
                field(Part::Millis, "Milliseconds", millis),
                field(Part::Then, "Then", then.said()),
            ],
            Self::Do { act, then } => {
                let (key, count) = if matches!(act, Act::SetNumber { .. } | Act::AddNumber { .. }) {
                    ("Slot", "Value")
                } else {
                    ("Number", "How many")
                };
                let mut fields = vec![
                    choice(Part::Act, "Does", act.word(), &ACTS),
                    field(Part::Key, key, act.key()),
                ];
                fields.extend(act.count().map(|held| field(Part::Count, count, held)));
                fields.extend(act.handed_fields());
                fields.push(field(Part::Then, "Then", then.said()));
                fields
            }
            Self::Offer { options } => (0..)
                .zip(options)
                .flat_map(|(at, offer)| offer.fields(at))
                .collect(),
            Self::Branch {
                checks,
                then,
                otherwise,
            } => {
                let mut fields = Vec::new();
                for (row, check) in (0..).zip(checks) {
                    let label = if row == 0 { "If" } else { "And if" };
                    let parts = [Part::If(row), Part::IfKey(row), Part::IfValue(row)];
                    fields.extend(check.fields(label, parts, &CONDITIONS));
                }
                fields.push(field(Part::Then, "True", then.said()));
                fields.push(field(Part::Else, "False", otherwise.said()));
                fields
            }
            Self::Random { ways } => (0..)
                .zip(ways)
                .flat_map(|(at, (weight, then))| {
                    [
                        field(Part::Weight(at), "Weight", weight),
                        field(Part::Way(at), "Then", then.said()),
                    ]
                })
                .collect(),
        }
    }

    /// Change what a field says. Nothing changes when it is refused.
    pub fn set(&mut self, part: Part, text: &str) -> Result<(), &'static str> {
        match (self, part) {
            (Self::Say { speaker, .. }, Part::Speaker) => *speaker = whole(text)?,
            (Self::Say { text: held, .. }, Part::Text) => *held = reworded(held, text),
            (Self::Say { text: held, .. }, Part::LineKey) => *held = renamed(held, text)?,
            (Self::Ask { into, .. }, Part::Into) => {
                let held = whole(text)?;
                if held >= MAX_ASKED {
                    return Err("A conversation keeps up to four typed answers: 0 to 3");
                }
                *into = held;
            }
            (Self::Call { dialogue, .. }, Part::Target) => {
                *dialogue = if text.is_empty() {
                    None
                } else {
                    Some(SymbolId::new(whole(text)?))
                };
            }
            (Self::Event { key, .. }, Part::Key) => *key = whole(text)?,
            (Self::Wait { millis, .. }, Part::Millis) => {
                let held = whole(text)?;
                if held == 0 || held > MAX_WAIT {
                    return Err("Wait from 1 millisecond to an hour (3600000)");
                }
                *millis = held;
            }
            (Self::Do { act, .. }, Part::Act) => {
                // A number that was set to zero moves at least one as another kind.
                let made = act.rekind(text).ok_or("Choose one of the actions")?;
                *act = slotted(made)?;
            }
            (Self::Do { act, .. }, Part::Key) => {
                let key = RowRef::Number(whole(text)?);
                let made = act.with(key, act.amount()).ok_or(NUMBER)?;
                *act = slotted(made)?;
            }
            (Self::Do { act, .. }, Part::Count) => {
                let count: u32 = whole(text)?;
                if count == 0 && !matches!(act, Act::SetNumber { .. }) {
                    return Err("Move or add at least one");
                }
                *act = act.with(act.key(), count).ok_or(NUMBER)?;
            }
            (Self::Do { act, .. }, part @ (Part::GiveKey | Part::GiveUnits)) => {
                *act = act.set_handed(part, text)?;
            }
            (Self::Offer { options }, Part::Answer(at, part)) => {
                let offer = options.get_mut(usize::from(at)).ok_or("No such answer")?;
                return offer.set(part, text);
            }
            (Self::Branch { checks, .. }, Part::If(row)) => {
                change_at(checks, row, Slot::Word, text)?;
            }
            (Self::Branch { checks, .. }, Part::IfKey(row)) => {
                change_at(checks, row, Slot::Key, text)?;
            }
            (Self::Branch { checks, .. }, Part::IfValue(row)) => {
                change_at(checks, row, Slot::Value, text)?;
            }
            (Self::Branch { otherwise, .. }, Part::Else) => *otherwise = Then::typed(text)?,
            (Self::Random { ways }, Part::Weight(at)) => {
                let weight = whole(text)?;
                if !(1..=MAX_WEIGHT).contains(&weight) {
                    return Err("A way weighs from 1 to 1000");
                }
                ways.get_mut(usize::from(at)).ok_or("No such way")?.0 = weight;
            }
            (Self::Random { ways }, Part::Way(at)) => {
                let then = Then::typed(text)?;
                ways.get_mut(usize::from(at)).ok_or("No such way")?.1 = then;
            }
            (beat, Part::Then) => match beat {
                Self::Say { then, .. }
                | Self::Ask { then, .. }
                | Self::Wait { then, .. }
                | Self::Call { then, .. }
                | Self::Event { then, .. }
                | Self::Do { then, .. }
                | Self::Branch { then, .. } => {
                    *then = Then::typed(text)?;
                }
                Self::Offer { .. } => return Err("An offer leads on by its answers"),
                Self::Random { .. } => return Err("A random point leads on by its ways"),
            },
            _ => return Err("That does not belong to this beat"),
        }
        Ok(())
    }
}

/// The new words of a line with the name it had, unless the new words name it.
fn reworded(held: &str, typed: &str) -> Box<str> {
    match (unkeyed(typed).1, unkeyed(held).1) {
        (named, name) if named.is_empty() && !name.is_empty() => keyed(typed, &name),
        _ => typed.into(),
    }
}

/// The line under another name; an empty name takes it away.
fn renamed(held: &str, name: &str) -> Result<Box<str>, &'static str> {
    let words = unkeyed(held).0;
    match name.trim() {
        "" => Ok(words.into()),
        name if Dialogue::is_line_key(name) => Ok(keyed(&words, name)),
        _ => Err(NAMED),
    }
}

fn keyed(words: &str, name: &str) -> Box<str> {
    [words, "{key ", name, "}"].concat().into()
}
