//! The names lines are translated by: each stands for one text in the whole document.

use crate::written::Wrong;
use std::collections::BTreeMap;
use visual::graph::SymbolId;
use visual::semantic::{Beat, Dialogue};

const TWO: &str = "Two lines have the same key but say different things; a key names one text";

/// Refuses a key that two different texts take: a translation could only say one of them.
pub(super) fn keys(found: &[(SymbolId, &str, &Dialogue)]) -> Result<(), Wrong> {
    let mut held: BTreeMap<String, String> = BTreeMap::new();
    for (id, _, dialogue) in found {
        for (at, beat) in dialogue.beats.iter().enumerate() {
            let said: Vec<&str> = match beat {
                Beat::Say { text, .. } => vec![text],
                Beat::Offer { options } => options
                    .iter()
                    .flat_map(|offer| [Some(&offer.text), offer.disabled.as_ref()])
                    .flatten()
                    .map(|text| &**text)
                    .collect(),
                _ => Vec::new(),
            };
            for text in said {
                let (Some(key), words) = Dialogue::template(text) else {
                    continue;
                };
                if *held.entry(key).or_insert_with(|| words.clone()) != words {
                    return Err(Wrong::beat(TWO, *id, at));
                }
            }
        }
    }
    Ok(())
}
