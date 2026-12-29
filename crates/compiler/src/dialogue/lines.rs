//! The names lines are translated and remembered by: each belongs to one line or one
//! answer of the whole project.

use crate::written::Wrong;
use std::collections::BTreeMap;
use visual::graph::SymbolId;
use visual::semantic::{Beat, Dialogue};

const TAKEN: &str =
    "Another text already has this key; each line and each answer takes a key of its own";
const EMPTY: &str = "A key mark names nothing; write a name after 'key' or take the mark away";

/// Refuses a key mark with no name, and a key that two lines or answers take: a translation
/// and a mark of what was seen could not tell them apart. The text of an answer and what it
/// says while it cannot be taken may share one only when they say the same.
pub(super) fn keys(found: &[(SymbolId, &str, &Dialogue)]) -> Result<(), Wrong> {
    let mut held = BTreeMap::new();
    for (id, _, dialogue) in found {
        for (at, beat) in dialogue.beats.iter().enumerate() {
            let said: Vec<(usize, &str)> = match beat {
                Beat::Say { text, .. } => vec![(0, text)],
                Beat::Offer { options } => options
                    .iter()
                    .enumerate()
                    .flat_map(|(answer, offer)| {
                        let texts = [Some(&offer.text), offer.disabled.as_ref()];
                        texts
                            .into_iter()
                            .flatten()
                            .map(move |text| (answer, &**text))
                    })
                    .collect(),
                _ => Vec::new(),
            };
            for (answer, text) in said {
                if Dialogue::names_nothing(text) {
                    return Err(Wrong::beat(EMPTY, *id, at));
                }
                let (Some(key), words) = Dialogue::template(text) else {
                    continue;
                };
                let taken = (*id, at, answer, words);
                if *held.entry(key).or_insert_with(|| taken.clone()) != taken {
                    return Err(Wrong::beat(TAKEN, *id, at));
                }
            }
        }
    }
    Ok(())
}
