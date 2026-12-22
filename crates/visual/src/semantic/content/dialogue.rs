//! A conversation as beats that lead to each other. The compiler writes it as
//! the state machine of the dialogue core; nothing here is run.

mod act;
mod edit;

pub use edit::{ACTS, Answer, CHECKS, Field, Part, STATES};
pub(super) use edit::{Slot, change, whole};

use super::ContentError;
use crate::graph::SymbolId;

pub const MAX_BEATS: usize = 512;
pub const MAX_OFFERS: usize = 16;
pub const MAX_LINE: usize = 512;
/// Variables the player can type into during one conversation.
pub const MAX_ASKED: u8 = 4;
/// The longest wait a conversation asks for, in milliseconds: an hour.
pub const MAX_WAIT: u32 = 3_600_000;
/// Numbers a game keeps for good, one digit of a line each.
pub const MAX_KEPT: u32 = 10;
/// Actions a run of beats may queue before the game takes them; the runtime holds the same number.
pub const MAX_QUEUED_ACTIONS: usize = 64;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Dialogue {
    /// The conversation begins at the first.
    pub beats: Vec<Beat>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Beat {
    /// A line, shown until the player goes on.
    Say {
        speaker: u16,
        text: Box<str>,
        then: Then,
    },
    /// What the player can answer.
    Offer { options: Vec<Offer> },
    /// Waits for the player to type, and keeps it in a variable of the conversation.
    Ask { into: u8, then: Then },
    /// Stops for this long, then goes on when the game says it is over.
    Wait { millis: u32, then: Then },
    /// Stops until the game says that this event key happened (the game calls the runner with it).
    Event { key: u32, then: Then },
    /// Runs another dialogue of the document, by its identity (none chosen yet), then goes on here.
    Call {
        dialogue: Option<SymbolId>,
        then: Then,
    },
    /// Asks something of another system, and goes on.
    Do { act: Act, then: Then },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Then {
    Beat(u32),
    End,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Offer {
    pub text: Box<str>,
    /// What it says while it cannot be taken.
    pub disabled: Option<Box<str>>,
    /// Hidden when it does not hold.
    pub shown: Check,
    /// Grayed when it does not hold.
    pub usable: Check,
    pub then: Then,
}

/// What a condition reads. The numbers are the ones the game gives its items,
/// quests and attributes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Check {
    #[default]
    Always,
    Item {
        key: u32,
        at_least: u32,
    },
    Quest {
        key: u32,
        state: u8,
    },
    Attribute {
        key: u32,
        at_least: u32,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Act {
    SendEvent(u32),
    AddTag(u32),
    RemoveTag(u32),
    GiveItem {
        key: u32,
        count: u32,
    },
    TakeItem {
        key: u32,
        count: u32,
    },
    StartQuest(u32),
    QuestEvent(u32),
    PlayCue(u32),
    ActivateAbility(u32),
    /// Takes `count` of item `key` and gives `units` of item `give`, as one exchange that
    /// happens whole or not at all.
    Trade {
        key: u32,
        count: u32,
        give: u32,
        units: u32,
    },
    /// Adds one to a number the game keeps for good, which a line can show as `{#n}`.
    Count(u32),
}

impl Then {
    const fn within(self, beats: usize) -> bool {
        match self {
            Self::Beat(at) => (at as usize) < beats,
            Self::End => true,
        }
    }
}

fn spoken(text: &str) -> bool {
    !text.is_empty() && text.chars().count() <= MAX_LINE && !text.chars().any(char::is_control)
}

impl Dialogue {
    /// Whether a beat calls the dialogue with this identity.
    pub fn calls(&self, target: SymbolId) -> bool {
        self.beats
            .iter()
            .any(|beat| matches!(beat, Beat::Call { dialogue: Some(id), .. } if *id == target))
    }

    /// The same with the dialogues it calls by their new identities.
    pub fn renamed(&mut self, symbol: &impl Fn(SymbolId) -> SymbolId) {
        for beat in &mut self.beats {
            if let Beat::Call {
                dialogue: Some(id), ..
            } = beat
            {
                *id = symbol(*id);
            }
        }
    }

    /// Whether it is one that can be kept and run.
    pub fn admit(&self) -> Result<(), ContentError> {
        let beats = self.beats.len();
        if beats > MAX_BEATS {
            return Err(ContentError::TooManyBeats);
        }
        self.beats.iter().try_for_each(|beat| beat.admit(beats))?;
        self.admit_runs()
    }

    /// Whether what follows is a line of the dialogue or its end.
    fn leads_to_line(&self, then: Then) -> bool {
        match then {
            Then::End => true,
            Then::Beat(at) => matches!(
                usize::try_from(at).ok().and_then(|at| self.beats.get(at)),
                Some(Beat::Say { .. })
            ),
        }
    }

    /// No run of actions leads back to itself, and none queues more than the game takes.
    fn admit_runs(&self) -> Result<(), ContentError> {
        let beats = self.beats.len();
        for start in 0..beats {
            let (mut at, mut hops, mut queued, mut trades) = (start, 0_usize, 0_usize, 0_usize);
            while let Some(Beat::Do { act, then }) = self.beats.get(at) {
                hops += 1;
                if hops > beats {
                    return Err(ContentError::ActionCycle);
                }
                if !matches!(act, Act::Count(_)) {
                    queued += 1;
                }
                trades += usize::from(matches!(act, Act::Trade { .. }));
                if matches!(act, Act::Trade { .. }) && !self.leads_to_line(*then) {
                    return Err(ContentError::TradeAlone);
                }
                let Then::Beat(next) = *then else { break };
                at = usize::try_from(next).map_err(|_| ContentError::Beat)?;
            }
            if trades > 0 && hops > 1 {
                return Err(ContentError::TradeAlone);
            }
            if queued > MAX_QUEUED_ACTIONS {
                return Err(ContentError::ActionLimit);
            }
        }
        Ok(())
    }
}

impl Beat {
    fn admit(&self, beats: usize) -> Result<(), ContentError> {
        let (said, then) = match self {
            Self::Say { text, then, .. } => (spoken(text), *then),
            Self::Ask { into, then } => (*into < MAX_ASKED, *then),
            Self::Wait { millis, then } => ((1..=MAX_WAIT).contains(millis), *then),
            Self::Call { then, .. } => (true, *then),
            Self::Event { then, .. } => (true, *then),
            Self::Do { act, then } => (act.admit(), *then),
            Self::Offer { options } => {
                if options.is_empty() || options.len() > MAX_OFFERS {
                    return Err(ContentError::Offers);
                }
                let each = |offer: &Offer| {
                    let disabled = offer.disabled.as_deref().is_none_or(spoken);
                    spoken(&offer.text) && disabled && offer.then.within(beats)
                };
                return if options.iter().all(each) {
                    Ok(())
                } else {
                    Err(ContentError::Beat)
                };
            }
        };
        if said && then.within(beats) {
            Ok(())
        } else {
            Err(ContentError::Beat)
        }
    }
}

impl Act {
    pub(super) const fn admit(self) -> bool {
        match self {
            Self::GiveItem { count, .. } | Self::TakeItem { count, .. } => count > 0,
            Self::Trade { count, units, .. } => count > 0 && units > 0,
            Self::Count(number) => number < MAX_KEPT,
            _ => true,
        }
    }
}

impl Dialogue {
    /// How many numbers kept for good it uses: one more than the highest it counts or shows.
    pub fn kept(&self) -> usize {
        let used = self.beats.iter().flat_map(|beat| match beat {
            Beat::Do {
                act: Act::Count(number),
                ..
            } => vec![*number as usize],
            Beat::Say { text, .. } => shown(text),
            _ => Vec::new(),
        });
        used.max().map_or(0, |highest| highest + 1)
    }
}

/// The numbers kept for good that a line shows: `{#3}` is the fourth.
fn shown(text: &str) -> Vec<usize> {
    text.match_indices("{#")
        .filter_map(|(at, _)| {
            let rest = text.get(at + 2..)?;
            let digit = rest.chars().next()?.to_digit(10)?;
            rest.get(1..)?.starts_with('}').then_some(digit as usize)
        })
        .collect()
}
