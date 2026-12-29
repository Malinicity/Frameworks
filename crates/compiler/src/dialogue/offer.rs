//! The beats that offer answers to the player.

use super::words::{all, open, state};
use super::{File, put};
use crate::written::Wrong;
use visual::graph::SymbolId;
use visual::semantic::{Beat, Check, Dialogue, Offer};

const BOUNDS: &str = "An answer or a branch asks from 1 to 8 conditions";

/// Refuses a list of conditions no document keeps, whoever handed it over.
pub(super) fn bounded(found: &[(SymbolId, &str, &Dialogue)]) -> Result<(), Wrong> {
    for (id, _, dialogue) in found {
        let out = dialogue.beats.iter().position(|beat| match beat {
            Beat::Branch { checks, .. } => !Check::bounded(checks),
            Beat::Offer { options } => options
                .iter()
                .any(|offer| !Check::bounded(&offer.shown) || !Check::bounded(&offer.usable)),
            _ => false,
        });
        if let Some(beat) = out {
            return Err(Wrong::beat(BOUNDS, *id, beat));
        }
    }
    Ok(())
}

impl File {
    pub(super) fn offer(
        &mut self,
        place: &str,
        options: &[Offer],
        own: usize,
        beats: usize,
        (arms, restores): (&mut String, &mut String),
    ) {
        let (wait, count) = ((own + 1).to_string(), options.len().to_string());
        let mut entries = Vec::new();
        for (k, offer) in options.iter().enumerate() {
            let text = [place, "_", &k.to_string()].concat();
            self.table(&text, &offer.text);
            let disabled = match &offer.disabled {
                Some(said) => {
                    let name = [&text, "D"].concat();
                    self.table(&name, said);
                    ["Some(&", &name, ")"].concat()
                }
                None => String::from("None"),
            };
            entries.push(
                [
                    "    Choice {\n        text: &",
                    &text,
                    ",\n        disabled_text: ",
                    &disabled,
                    ",\n    },\n",
                ]
                .concat(),
            );
        }
        let menu = ["M", &place[1..]].concat();
        put(
            &mut self.body,
            &["static ", &menu, ": [Choice; ", &count, "] = [\n"],
        );
        entries.iter().for_each(|entry| self.body.push_str(entry));
        self.body.push_str("];\n");
        let sets: Vec<String> = options
            .iter()
            .enumerate()
            .filter_map(|(k, offer)| {
                if open(&offer.shown) && open(&offer.usable) {
                    return None;
                }
                let (shown, usable) = (all("cx.view", &offer.shown), all("cx.view", &offer.usable));
                Some(
                    [
                        "                    set.set(",
                        &k.to_string(),
                        ", shown(",
                        &shown,
                        ", ",
                        &usable,
                        "));\n",
                    ]
                    .concat(),
                )
            })
            .collect();
        for offer in options {
            self.needs(&offer.shown);
            self.needs(&offer.usable);
        }
        let mutable = if sets.is_empty() { "" } else { "mut " };
        self.shown |= !sets.is_empty();
        put(
            arms,
            &[
                "{\n                    let Some(",
                mutable,
                "set) = ChoiceSet::new(&",
                &menu,
                ") else {\n                        return Step::End;\n                    };\n",
            ],
        );
        sets.iter().for_each(|set| arms.push_str(set));
        put(
            arms,
            &[
                "                    cx.session.goto(StateId(",
                &wait,
                "));\n                    cx.presenting(StateId(",
                &own.to_string(),
                "));\n                    return Step::Prompt(Prompt::Choices(set));\n                }\n",
            ],
        );
        put(arms, &["                ", &wait, " => match &input {\n"]);
        for (k, offer) in options.iter().enumerate() {
            put(
                arms,
                &[
                    "                    Input::Choose(",
                    &k.to_string(),
                    ") => state = ",
                    &state(offer.then, beats),
                    ",\n",
                ],
            );
        }
        arms.push_str(
            "                    _ => return Step::Failed(DialogueError::UnexpectedInput),\n                },\n",
        );
        put(
            restores,
            &[
                "            (",
                &own.to_string(),
                ", ",
                &wait,
                ") => ChoiceSet::restored(&",
                &menu,
                ", masks.0, masks.1).map(Prompt::Choices),\n",
            ],
        );
        self.uses.extend([
            "Choice",
            "ChoiceSet",
            "DialogueError",
            "Prompt",
            "StateId",
            "Step",
            "Input",
        ]);
        if self.shown {
            self.uses.insert("ChoiceState");
        }
    }
}
