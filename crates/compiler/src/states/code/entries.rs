//! For each state, the path chosen when it is entered.

use super::{Tree, first_of, literal_number, slice, text};
use crate::dialogue::words::read;
use crate::states::Words;
use visual::semantic::{Check, TagAsk, TreePick, TreeScore, TreeState};

impl Tree<'_> {
    /// Whether any group of the tree draws: its entries then take the seed.
    fn draws(&self) -> bool {
        self.states
            .iter()
            .enumerate()
            .any(|(at, state)| state.pick == TreePick::Weighted && !self.leaf(at))
    }

    /// The call that asks for the path of the state at `at`.
    pub(super) fn call_into(&self, at: usize) -> String {
        let given = if self.draws() {
            "(select, facts)"
        } else {
            "(facts)"
        };
        text(&["into_", &at.to_string(), given])
    }

    /// Its own path when the state is a leaf, or that of one of its children,
    /// asking for its tag first.
    pub(super) fn entries(&self) -> String {
        let mut out = String::new();
        for (at, state) in self.states.iter().enumerate() {
            let leaf = self.leaf(at);
            let asks = state.asks != Check::Always;
            let reads = !state.requires.is_empty() || asks || state.needs.is_some() || !leaf;
            let facts = if reads { "facts" } else { "_" };
            let body = [self.guards(state), self.chosen(at, state)].concat();
            let select = match (self.draws(), leaf) {
                (false, _) => "",
                (true, true) => "_: &mut Selection<'_, Compiled>, ",
                (true, false) => "select: &mut Selection<'_, Compiled>, ",
            };
            out.push_str(&text(&[
                "\nfn into_",
                &at.to_string(),
                "(",
                select,
                facts,
                ": &Facts<'_>) -> Option<&'static [StateId]> {\n",
                &body,
                "}\n",
            ]));
        }
        out
    }

    /// When the tags of the actor are not those the state asks for.
    fn lacking(&self, state: &TreeState) -> Option<String> {
        let asked = state.requires.iter().map(|tag| {
            let at = Words::number(&self.words.tags, tag);
            text(&["facts.has(", &at.to_string(), ")"])
        });
        let asked: Vec<String> = asked.collect();
        if asked.is_empty() {
            return None;
        }
        let held = match state.matching {
            TagAsk::All => asked.join(" && "),
            TagAsk::Any | TagAsk::Absent => asked.join(" || "),
        };
        let one = asked.len() == 1;
        Some(match state.matching {
            TagAsk::Absent => held,
            TagAsk::All | TagAsk::Any if one => text(&["!", &held]),
            TagAsk::All | TagAsk::Any => text(&["!(", &held, ")"]),
        })
    }

    /// What must hold for the state to be entered at all.
    fn guards(&self, state: &TreeState) -> String {
        let mut body = String::new();
        if let Some(refused) = self.lacking(state) {
            body.push_str(&text(&[
                "    if ",
                &refused,
                " {\n        return None;\n    }\n",
            ]));
        }
        if state.asks != Check::Always {
            body.push_str(&text(&[
                "    let held = ",
                &read("facts", state.asks),
                ";\n    if !held {\n        return None;\n    }\n",
            ]));
        }
        if let Some(need) = state.needs {
            // Nothing to read is no number, and so never enough.
            body.push_str(&text(&[
                "    let value = facts.value(",
                &need.variable.to_string(),
                ");\n    if value.is_nan() || value < ",
                &literal_number(need.at_least),
                " {\n        return None;\n    }\n",
            ]));
        }
        body
    }

    /// The path the state ends on: its own, or that of the child it picks.
    fn chosen(&self, at: usize, state: &TreeState) -> String {
        if self.leaf(at) {
            return text(&["    Some(P", &at.to_string(), ")\n"]);
        }
        let children: Vec<(usize, &TreeState)> = self
            .states
            .iter()
            .enumerate()
            .filter(|(_, child)| child.parent.map(usize::from) == Some(at))
            .collect();
        let calls = children.iter().map(|(child, _)| self.call_into(*child));
        if state.pick == TreePick::Ordered {
            return text(&["    ", &first_of(calls), "\n"]);
        }
        let calls: Vec<String> = calls.collect();
        let paths = text(&["    let paths = [", &calls.join(", "), "];\n"]);
        let chosen = if state.pick == TreePick::Highest {
            let scores = slice(children.iter().map(|(_, child)| score(child.score)));
            text(&["    states_core::best(&paths, ", &scores, ")\n"])
        } else {
            let weights = slice(children.iter().map(|(_, child)| child.weight.0.to_string()));
            text(&["    select.weighted(&paths, ", &weights, ")\n"])
        };
        [paths, chosen].concat()
    }
}

/// What a child is worth, as the facts read it.
fn score(score: TreeScore) -> String {
    match score {
        TreeScore::None => String::from("0.0_f64"),
        TreeScore::Variable(variable) => text(&["facts.value(", &variable.to_string(), ")"]),
        TreeScore::Attribute(row) => text(&["facts.attribute(", &row.to_string(), ")"]),
    }
}
