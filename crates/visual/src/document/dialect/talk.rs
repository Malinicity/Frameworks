//! What a dialogue says that an older schema could not.

use super::DocumentData;
use crate::semantic::{Act, Beat, Check, Held};

impl DocumentData {
    /// Whether a dialogue keeps a number of its own.
    pub(super) fn uses_numbers(&self) -> bool {
        let number = |check| matches!(check, Check::Number { .. });
        let mut contents = self.symbols.contents.iter();
        contents.any(|held| match &held.what {
            Held::Dialogue(dialogue) => dialogue.beats.iter().any(|beat| match beat {
                Beat::Do { act, .. } => {
                    matches!(act, Act::SetNumber { .. } | Act::AddNumber { .. })
                }
                Beat::Branch { check, .. } => number(*check),
                Beat::Offer { options } => options
                    .iter()
                    .any(|offer| number(offer.shown) || number(offer.usable)),
                _ => false,
            }),
            _ => false,
        })
    }

    /// Whether a dialogue branches, or asks whether a tag is held.
    pub(super) fn uses_branches(&self) -> bool {
        let tag = |check| matches!(check, Check::Tag { .. });
        let mut contents = self.symbols.contents.iter();
        contents.any(|held| match &held.what {
            Held::Dialogue(dialogue) => dialogue.beats.iter().any(|beat| match beat {
                Beat::Branch { .. } => true,
                Beat::Offer { options } => options
                    .iter()
                    .any(|offer| tag(offer.shown) || tag(offer.usable)),
                _ => false,
            }),
            _ => false,
        })
    }

    /// Whether a dialogue trades two items in one act.
    pub(in crate::document) fn uses_trade(&self) -> bool {
        self.symbols.contents.iter().any(|held| {
            matches!(&held.what, Held::Dialogue(dialogue) if dialogue.beats.iter().any(|beat| matches!(beat, Beat::Do { act: Act::Trade { .. }, .. })))
        })
    }
}
