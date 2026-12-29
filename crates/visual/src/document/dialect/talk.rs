//! What a dialogue says that an older schema could not.

use super::DocumentData;
use crate::semantic::{Act, Beat, Check, Content, Dialogue, Held};

impl DocumentData {
    /// Whether a dialogue draws a way by chance, asks for a quest that is ready or
    /// names a line.
    pub(super) fn uses_later_talk(&self) -> bool {
        let ready = |check: &Check| {
            matches!(
                check,
                Check::Quest {
                    state: Check::READY,
                    ..
                }
            )
        };
        let named = |text: &str| Dialogue::template(text).0.is_some();
        let mut contents = self.symbols.contents.iter().filter_map(Content::dialogue);
        contents.any(|dialogue| {
            dialogue.beats.iter().any(|beat| match beat {
                Beat::Random { .. } => true,
                Beat::Branch { checks, .. } => checks.iter().any(ready),
                Beat::Say { text, .. } => named(text),
                Beat::Offer { options } => options.iter().any(|offer| {
                    offer.shown.iter().chain(&offer.usable).any(ready)
                        || named(&offer.text)
                        || offer.disabled.as_deref().is_some_and(named)
                }),
                _ => false,
            })
        })
    }

    /// Whether a dialogue or a tree names a row that it refers to.
    pub(super) fn names_rows(&self) -> bool {
        let mut contents = self.symbols.contents.iter();
        contents.any(|held| {
            let rows = held.what.rows_named();
            rows.iter().any(|(_, row)| row.name().is_some())
        })
    }

    /// Whether a dialogue keeps a number of its own.
    pub(super) fn uses_numbers(&self) -> bool {
        let number = |check: &Check| matches!(check, Check::Number { .. });
        let mut contents = self.symbols.contents.iter();
        contents.any(|held| match &held.what {
            Held::Dialogue(dialogue) => dialogue.beats.iter().any(|beat| match beat {
                Beat::Do { act, .. } => {
                    matches!(act, Act::SetNumber { .. } | Act::AddNumber { .. })
                }
                Beat::Branch { checks, .. } => checks.iter().any(number),
                Beat::Offer { options } => options
                    .iter()
                    .any(|offer| offer.shown.iter().chain(&offer.usable).any(number)),
                _ => false,
            }),
            _ => false,
        })
    }

    /// Whether a dialogue branches, or asks whether a tag is held.
    pub(super) fn uses_branches(&self) -> bool {
        let tag = |check: &Check| matches!(check, Check::Tag { .. });
        let mut contents = self.symbols.contents.iter();
        contents.any(|held| match &held.what {
            Held::Dialogue(dialogue) => dialogue.beats.iter().any(|beat| match beat {
                Beat::Branch { .. } => true,
                Beat::Offer { options } => options
                    .iter()
                    .any(|offer| offer.shown.iter().chain(&offer.usable).any(tag)),
                _ => false,
            }),
            _ => false,
        })
    }

    /// Whether an answer or a branch asks several conditions at once.
    pub(super) fn gathers_conditions(&self) -> bool {
        let several = |checks: &[Check]| checks.len() > 1;
        let mut contents = self.symbols.contents.iter().filter_map(Content::dialogue);
        contents.any(|dialogue| {
            dialogue.beats.iter().any(|beat| match beat {
                Beat::Branch { checks, .. } => several(checks),
                Beat::Offer { options } => options
                    .iter()
                    .any(|offer| several(&offer.shown) || several(&offer.usable)),
                _ => false,
            })
        })
    }

    /// Whether a dialogue trades two items in one act.
    pub(in crate::document) fn uses_trade(&self) -> bool {
        self.symbols.contents.iter().any(|held| {
            matches!(&held.what, Held::Dialogue(dialogue) if dialogue.beats.iter().any(|beat| matches!(beat, Beat::Do { act: Act::Trade { .. }, .. })))
        })
    }
}
