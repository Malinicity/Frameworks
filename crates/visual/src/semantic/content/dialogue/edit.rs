//! What an editor shows of a beat as fields, and how a field that was typed
//! changes it. The rules live here so every surface edits alike.

use super::{Act, Beat, Check, Dialogue, MAX_ASKED, MAX_BEATS, MAX_OFFERS, MAX_WAIT, Offer, Then};
use crate::graph::SymbolId;

mod check;
mod trade;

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
    Then,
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

pub const ACTS: [&str; 11] = [
    "send", "tag", "untag", "give", "take", "trade", "start", "happen", "cue", "ability", "count",
];
pub const CHECKS: [&str; 4] = ["always", "item", "quest", "attribute"];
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
                let mut fields = vec![
                    choice(Part::Act, "Does", act.word(), &ACTS),
                    field(Part::Key, "Number", act.key()),
                ];
                fields.extend(
                    act.count()
                        .map(|count| field(Part::Count, "How many", count)),
                );
                fields.extend(act.handed_fields());
                fields.push(field(Part::Then, "Then", then.said()));
                fields
            }
            Self::Offer { options } => (0..)
                .zip(options)
                .flat_map(|(at, offer)| offer.fields(at))
                .collect(),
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
                let made = Act::make(text, act.key(), act.amount());
                *act = made.ok_or("Choose one of the actions")?;
            }
            (Self::Do { act, .. }, Part::Key) => {
                let key = whole(text)?;
                *act = act.with(key, act.amount());
            }
            (Self::Do { act, .. }, Part::Count) => {
                let count: u32 = whole(text)?;
                if count == 0 {
                    return Err("Move at least one");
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
            (beat, Part::Then) => match beat {
                Self::Say { then, .. }
                | Self::Ask { then, .. }
                | Self::Wait { then, .. }
                | Self::Call { then, .. }
                | Self::Event { then, .. }
                | Self::Do { then, .. } => {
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
        }
    }
}

impl Offer {
    fn fields(&self, at: u8) -> Vec<Field> {
        let mut fields = vec![
            field(Part::Answer(at, Answer::Text), "Text", &self.text),
            field(
                Part::Answer(at, Answer::Disabled),
                "Text while it cannot be taken",
                said(&self.disabled),
            ),
        ];
        let parts = [
            (
                self.shown,
                "Shown if",
                [Answer::Shown, Answer::ShownKey, Answer::ShownValue],
            ),
            (
                self.usable,
                "Usable if",
                [Answer::Usable, Answer::UsableKey, Answer::UsableValue],
            ),
        ];
        for (check, label, [word, key, value]) in parts {
            fields.push(choice(Part::Answer(at, word), label, check.word(), &CHECKS));
            if check != Check::Always {
                let (number, compared) = check.pair();
                fields.push(field(Part::Answer(at, key), "Number", number));
                fields.push(match check {
                    Check::Quest { .. } => {
                        let named = usize::try_from(compared)
                            .ok()
                            .and_then(|state| STATES.get(state))
                            .copied();
                        let now = match named {
                            Some(name) => name.to_string(),
                            None => compared.to_string(),
                        };
                        choice(Part::Answer(at, value), "State", &now, &STATES)
                    }
                    _ => field(Part::Answer(at, value), "At least", compared),
                });
            }
        }
        fields.push(field(
            Part::Answer(at, Answer::Then),
            "Then",
            self.then.said(),
        ));
        fields
    }

    fn set(&mut self, part: Answer, text: &str) -> Result<(), &'static str> {
        match part {
            Answer::Text => self.text = text.into(),
            Answer::Disabled => {
                self.disabled = Some(text).filter(|text| !text.is_empty()).map(Into::into);
            }
            Answer::Shown => self.shown = change(self.shown, Slot::Word, text)?,
            Answer::ShownKey => self.shown = change(self.shown, Slot::Key, text)?,
            Answer::ShownValue => {
                self.shown = change(self.shown, Slot::Value, text)?;
            }
            Answer::Usable => self.usable = change(self.usable, Slot::Word, text)?,
            Answer::UsableKey => {
                self.usable = change(self.usable, Slot::Key, text)?;
            }
            Answer::UsableValue => {
                self.usable = change(self.usable, Slot::Value, text)?;
            }
            Answer::Then => self.then = Then::typed(text)?,
        }
        Ok(())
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
            "offer" => {
                let mut beat = Beat::Offer {
                    options: Vec::new(),
                };
                beat.add_answer();
                beat
            }
            _ => return None,
        };
        self.beats.push(beat);
        Some(self.beats.len() - 1)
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

fn said(text: &Option<Box<str>>) -> &str {
    match text {
        Some(text) => text,
        None => "",
    }
}

#[derive(Clone, Copy)]
pub(in crate::semantic::content) enum Slot {
    Word,
    Key,
    Value,
}

pub(in crate::semantic::content) fn change(
    check: Check,
    slot: Slot,
    text: &str,
) -> Result<Check, &'static str> {
    let (key, value) = check.pair();
    let (word, key, value) = match slot {
        // Attributes count from one, so none is the one a new condition starts at.
        Slot::Word if text == "attribute" => (text, key.max(1), value),
        Slot::Word => (text, key, value),
        Slot::Key => (check.word(), whole(text)?, value),
        Slot::Value => (check.word(), key, value_of(check, text)?),
    };
    if word == "attribute" && key == 0 {
        return Err("Attributes count from 1");
    }
    Check::make(word, key, value).ok_or("Choose one of the conditions")
}

/// What a condition compares with: a quest state may be said by its name.
fn value_of(check: Check, text: &str) -> Result<u32, &'static str> {
    if matches!(check, Check::Quest { .. })
        && let Some(at) = STATES.iter().position(|name| *name == text.trim())
    {
        return u32::try_from(at).map_err(|_| NUMBER);
    }
    whole(text)
}
