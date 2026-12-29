//! The identity of every point of a dialogue that presents something, which is what a saved
//! memory keeps a mark under. It comes from what the beat says, not from where it stands or
//! leads, so a beat that is inserted, removed or moved changes no other identity. Beats that
//! say the same are told apart by their order among themselves. A line with a key keeps its
//! point whatever its words become; a line without one, once its words are edited,
//! is a new point, and its old mark is dropped when a memory is loaded.
//!
//! These values are written into the records of games already released: the way they are made
//! must not change.

use crate::fnv::Fnv;
use std::collections::BTreeMap;
use visual::semantic::{Beat, Dialogue};

/// What a beat presents, or `None` for one that runs without stopping. A line that names
/// itself is the same point whatever it says.
fn said(beat: &Beat) -> Option<Fnv> {
    let mut hash = Fnv::new();
    hash.field(b"point-v1");
    match beat {
        Beat::Say { speaker, text, .. } => match Dialogue::template(text).0 {
            Some(key) => {
                hash.field(b"key");
                hash.blob(key.as_bytes());
            }
            None => {
                hash.field(b"say");
                hash.number(u128::from(*speaker));
                hash.blob(text.as_bytes());
            }
        },
        Beat::Offer { options } => {
            hash.field(b"offer");
            for offer in options {
                match Dialogue::template(&offer.text).0 {
                    Some(key) => {
                        hash.field(b"key");
                        hash.blob(key.as_bytes());
                    }
                    None => hash.blob(offer.text.as_bytes()),
                }
            }
        }
        Beat::Ask { into, .. } => {
            hash.field(b"ask");
            hash.number(u128::from(*into));
        }
        Beat::Wait { millis, .. } => {
            hash.field(b"wait");
            hash.number(u128::from(*millis));
        }
        Beat::Event { key, .. } => {
            hash.field(b"event");
            hash.number(u128::from(*key));
        }
        Beat::Call { .. } | Beat::Do { .. } | Beat::Branch { .. } | Beat::Random { .. } => {
            return None;
        }
    }
    Some(hash)
}

/// The state that presents each such beat and its identity, unique in the dialogue.
pub(crate) fn identities(dialogue: &Dialogue) -> Vec<(usize, u64)> {
    let mut alike = BTreeMap::new();
    let points = dialogue.beats.iter().enumerate().filter_map(|(at, beat)| {
        let mut hash = said(beat)?;
        let before: &mut u64 = alike.entry(hash.finish()).or_default();
        hash.number(u128::from(*before));
        *before += 1;
        Some((2 * at, hash.finish()))
    });
    points.collect()
}

#[cfg(test)]
mod tests {
    use super::identities;
    use visual::semantic::{Beat, Check, Dialogue, Offer, Then};

    fn say(speaker: u16, text: &str) -> Beat {
        Beat::Say {
            speaker,
            text: text.into(),
            then: Then::End,
        }
    }

    fn offer(texts: [&str; 2]) -> Beat {
        let answer = |text: &str| Offer {
            text: text.into(),
            disabled: None,
            shown: vec![Check::Always],
            usable: vec![Check::Always],
            then: Then::End,
        };
        Beat::Offer {
            options: texts.map(answer).into(),
        }
    }

    fn of(beats: Vec<Beat>) -> Vec<u64> {
        let found = identities(&Dialogue { beats });
        found.into_iter().map(|(_, identity)| identity).collect()
    }

    #[test]
    fn a_line_with_a_key_keeps_its_point_whatever_its_words_become() {
        let kept = of(vec![say(1, "Welcome.{key hello}")]);
        assert_eq!(kept, of(vec![say(2, "Good day, friend. {key hello}")]));
        assert_ne!(kept, of(vec![say(1, "Welcome.{key other}")]));
        assert_ne!(of(vec![say(1, "Welcome.")]), of(vec![say(1, "Good day.")]));
        let twice = of(vec![say(1, "Hm.{key hm}"), say(1, "Hm.{key hm}")]);
        assert_ne!(twice.first(), twice.last());
        let answers = of(vec![offer(["Buy{key buy}", "Leave"])]);
        assert_eq!(answers, of(vec![offer(["I will buy{key buy}", "Leave"])]));
        assert_ne!(answers, of(vec![offer(["Buy{key buy}", "Go"])]));
    }
}
