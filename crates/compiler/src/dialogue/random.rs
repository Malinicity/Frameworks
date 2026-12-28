//! The beats that take a way by chance.

use super::words::state;
use super::{File, put};
use visual::semantic::Then;

impl File {
    /// The arm of a random point: the core draws the way and counts the visit.
    pub(super) fn random(
        &mut self,
        arms: &mut String,
        ways: &[(u32, Then)],
        own: usize,
        beats: usize,
    ) {
        let weights: Vec<String> = ways.iter().map(|way| way.0.to_string()).collect();
        put(
            arms,
            &[
                "{\n                    state = match cx.pick(StateId(",
                &own.to_string(),
                "), &[",
                &weights.join(", "),
                "]) {\n",
            ],
        );
        for (at, (_, then)) in ways.iter().enumerate() {
            // The last way takes every draw the others left, so no draw is without one.
            let drawn = if at + 1 == ways.len() {
                String::from("_")
            } else {
                at.to_string()
            };
            put(
                arms,
                &[
                    "                        Ok(",
                    &drawn,
                    ") => ",
                    &state(*then, beats),
                    ",\n",
                ],
            );
        }
        arms.push_str(
            "                        Err(error) => return Step::Failed(error),\n                    };\n                }\n",
        );
        self.uses.extend(["StateId", "Step"]);
    }
}
