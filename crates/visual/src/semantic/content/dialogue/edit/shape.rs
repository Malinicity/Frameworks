//! What changes the shape of a dialogue: beats, answers and ways added and taken away, with
//! the links between them kept.

use super::{Act, Beat, Check, Dialogue, MAX_BEATS, MAX_OFFERS, Offer, RowRef, Then};

impl Beat {
    /// One more answer of an offer, or way of a random point, when there is room.
    pub fn add_answer(&mut self) -> bool {
        match self {
            Self::Offer { options } if options.len() < MAX_OFFERS => {
                options.push(Offer {
                    text: "...".into(),
                    disabled: None,
                    shown: Check::Always,
                    usable: Check::Always,
                    then: Then::End,
                });
            }
            Self::Random { ways } if ways.len() < MAX_OFFERS => ways.push((1, Then::End)),
            _ => return false,
        }
        true
    }

    /// Take an answer or a way away, as long as one remains.
    pub fn remove_answer(&mut self, at: usize) -> bool {
        match self {
            Self::Offer { options } if options.len() > 1 && at < options.len() => {
                options.remove(at);
            }
            Self::Random { ways } if ways.len() > 1 && at < ways.len() => {
                ways.remove(at);
            }
            _ => return false,
        }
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
            Self::Random { ways } => ways.iter_mut().for_each(|way| each(&mut way.1)),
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
                act: Act::StartQuest(RowRef::Number(0)),
                then: Then::End,
            },
            "branch" => Beat::Branch {
                check: Check::Tag {
                    key: RowRef::Number(0),
                },
                then: Then::End,
                otherwise: Then::End,
            },
            "random" => Beat::Random {
                ways: vec![(1, Then::End), (1, Then::End)],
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
        // conversation now leads to the new one. An offer, a branch and a random
        // point name their ways out themselves.
        if let Some(last) = self.beats.last_mut()
            && !matches!(
                last,
                Beat::Offer { .. } | Beat::Branch { .. } | Beat::Random { .. }
            )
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
