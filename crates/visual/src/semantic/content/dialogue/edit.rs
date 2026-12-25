//! What an editor shows of a beat as fields, and how a field that was typed
//! changes it. The rules live here so every surface edits alike.

use super::{
    Act, Beat, Check, Dialogue, MAX_ASKED, MAX_BEATS, MAX_NUMBERS, MAX_OFFERS, MAX_WAIT, Offer,
    Then,
};
use crate::graph::SymbolId;

mod check;
mod offer;
mod trade;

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
    /// The condition of a branch, the number it reads and what it compares with.
    If,
    IfKey,
    IfValue,
    /// Where a branch leads when its condition does not hold.
    Else,
    /// A part of the answer at this place of an offer.
    Answer(u8, Answer),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Answer {
    Text,
    Disabled,
    Shown,
    ShownKey,
    ShownValue,
    Usable,
    UsableKey,
    UsableValue,
    Then,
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
                field(Part::Text, "Text", text),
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
                check,
                then,
                otherwise,
            } => {
                let parts = [Part::If, Part::IfKey, Part::IfValue];
                let mut fields = check.fields("If", parts, &CONDITIONS);
                fields.push(field(Part::Then, "True", then.said()));
                fields.push(field(Part::Else, "False", otherwise.said()));
                fields
            }
        }
    }

    /// Change what a field says. Nothing changes when it is refused.
    pub fn set(&mut self, part: Part, text: &str) -> Result<(), &'static str> {
        match (self, part) {
            (Self::Say { speaker, .. }, Part::Speaker) => *speaker = whole(text)?,
            (Self::Say { text: held, .. }, Part::Text) => *held = text.into(),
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
                let made = Act::make(text, act.key(), act.amount().max(1));
                let made = made.ok_or("Choose one of the actions")?;
                *act = slotted(made)?;
            }
            (Self::Do { act, .. }, Part::Key) => {
                let key = whole(text)?;
                *act = slotted(act.with(key, act.amount()))?;
            }
            (Self::Do { act, .. }, Part::Count) => {
                let count: u32 = whole(text)?;
                if count == 0 && !matches!(act, Act::SetNumber { .. }) {
                    return Err("Move or add at least one");
                }
                *act = act.with(act.key(), count);
            }
            (Self::Do { act, .. }, part @ (Part::GiveKey | Part::GiveUnits)) => {
                *act = act.set_handed(part, text)?;
            }
            (Self::Offer { options }, Part::Answer(at, part)) => {
                let offer = options.get_mut(usize::from(at)).ok_or("No such answer")?;
                return offer.set(part, text);
            }
            (Self::Branch { check, .. }, Part::If) => *check = change(*check, Slot::Word, text)?,
            (Self::Branch { check, .. }, Part::IfKey) => *check = change(*check, Slot::Key, text)?,
            (Self::Branch { check, .. }, Part::IfValue) => {
                *check = change(*check, Slot::Value, text)?;
            }
            (Self::Branch { otherwise, .. }, Part::Else) => *otherwise = Then::typed(text)?,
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
            },
            _ => return Err("That does not belong to this beat"),
        }
        Ok(())
    }

    /// One more answer, when there is room.
    pub fn add_answer(&mut self) -> bool {
        let Self::Offer { options } = self else {
            return false;
        };
        if options.len() >= MAX_OFFERS {
            return false;
        }
        options.push(Offer {
            text: "...".into(),
            disabled: None,
            shown: Check::Always,
            usable: Check::Always,
            then: Then::End,
        });
        true
    }

    /// Take an answer away, as long as one remains.
    pub fn remove_answer(&mut self, at: usize) -> bool {
        let Self::Offer { options } = self else {
            return false;
        };
        if options.len() < 2 || at >= options.len() {
            return false;
        }
        options.remove(at);
        true
    }

    fn goes_to(&mut self, mut each: impl FnMut(&mut Then)) {
        match self {
            Self::Say { then, .. }
            | Self::Ask { then, .. }
            | Self::Wait { then, .. }
            | Self::Call { then, .. }
            | Self::Event { then, .. }
            | Self::Do { then, .. } => each(then),
            Self::Offer { options } => options.iter_mut().for_each(|offer| each(&mut offer.then)),
            Self::Branch {
                then, otherwise, ..
            } => {
                each(then);
                each(otherwise);
            }
        }
    }
}

impl Dialogue {
    /// A new beat of the kind, at the end. `None` when there is no room or no such kind.
    pub fn add(&mut self, kind: &str) -> Option<usize> {
        if self.beats.len() >= MAX_BEATS {
            return None;
        }
        let beat = match kind {
            "say" => Beat::Say {
                speaker: 0,
                text: "...".into(),
                then: Then::End,
            },
            "ask" => Beat::Ask {
                into: 0,
                then: Then::End,
            },
            "event" => Beat::Event {
                key: 0,
                then: Then::End,
            },
            "call" => Beat::Call {
                dialogue: None,
                then: Then::End,
            },
            "wait" => Beat::Wait {
                millis: 1000,
                then: Then::End,
            },
            "do" => Beat::Do {
                act: Act::StartQuest(0),
                then: Then::End,
            },
            "branch" => Beat::Branch {
                check: Check::Tag { key: 0 },
                then: Then::End,
                otherwise: Then::End,
            },
            "offer" => {
                let mut beat = Beat::Offer {
                    options: Vec::new(),
                };
                beat.add_answer();
                beat
            }
            _ => return None,
        };
        let added = self.beats.len();
        // What is written in order is said in order: the beat that ended the
        // conversation now leads to the new one. An offer and a branch name their
        // ways out themselves.
        if let Some(last) = self.beats.last_mut()
            && !matches!(last, Beat::Offer { .. } | Beat::Branch { .. })
            && let Ok(added) = u32::try_from(added)
        {
            last.goes_to(|then| {
                if *then == Then::End {
                    *then = Then::Beat(added);
                }
            });
        }
        self.beats.push(beat);
        Some(added)
    }

    /// Take a beat away. What led to it now ends; the beats after it move up.
    pub fn remove(&mut self, at: usize) {
        if at >= self.beats.len() {
            return;
        }
        self.beats.remove(at);
        for beat in &mut self.beats {
            beat.goes_to(|then| {
                *then = match *then {
                    Then::Beat(to) if to as usize == at => Then::End,
                    Then::Beat(to) if to as usize > at => Then::Beat(to - 1),
                    other => other,
                };
            });
        }
    }
}
