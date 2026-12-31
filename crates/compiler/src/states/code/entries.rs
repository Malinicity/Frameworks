//! For each state, the path chosen when it is entered, and what must hold
//! above it when a rule goes straight there.

use super::{Tree, first_of, literal_number, slice, text};
use crate::dialogue::words::read;
use crate::states::Words;
use std::collections::BTreeSet;
use visual::semantic::{Amount, Check, Compare, TagAsk, TreePick, TreeScore, TreeState};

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
            let tagged = !state.requires.is_empty() || !state.groups.is_empty();
            let needed = state.needs.is_some() || !state.compares.is_empty();
            let reads = tagged || asks || needed || !leaf;
            let facts = if reads { "facts" } else { "_" };
            let body = [
                self.started(at),
                self.guards(at, state),
                self.chosen(at, state),
            ]
            .concat();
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

    /// For the root of a call: the choice into it reads the variables of its
    /// own as they start over on entering, not as the last call left them.
    /// Nothing when it reads none, and rules inside the call, which never come
    /// through here, read them as they are.
    fn started(&self, at: usize) -> String {
        let Some((_, fresh)) = self.fresh.iter().find(|(root, _)| *root == at) else {
            return String::new();
        };
        let read = self.read_below(at);
        let starts = fresh.iter().filter(|variable| read.contains(variable));
        let starts = starts.filter_map(|variable| {
            let start = &self.tree.variables.get(usize::from(*variable))?.start;
            let (place, start) = (variable.to_string(), super::literal(start));
            Some(text(&["(", &place, ", ", &start, ")"]))
        });
        let starts: Vec<String> = starts.collect();
        if starts.is_empty() {
            return String::new();
        }
        let starts = starts.join(", ");
        text(&["    let facts = &facts.starting(&[", &starts, "]);\n"])
    }

    /// The variables choosing into `at` reads: what it and those under it
    /// need, and what those under it that are chosen by score are worth.
    fn read_below(&self, at: usize) -> Vec<u16> {
        let below = (0..self.states.len()).filter(|held| self.way(*held).contains(&at));
        let read = below.filter_map(|held| {
            let state = self.states.get(held)?;
            let above = state.parent.filter(|_| held != at);
            let above = above.and_then(|parent| self.states.get(usize::from(parent)));
            let scored = match state.score {
                TreeScore::Variable(variable) => above
                    .is_some_and(|above| above.pick == TreePick::Highest)
                    .then_some(variable),
                TreeScore::None | TreeScore::Attribute(_) => None,
            };
            let compared = state.compares.iter().map(|held| held.variable);
            let needed = state.needs.map(|need| need.variable);
            Some((needed.into_iter().chain(compared), scored))
        });
        read.flat_map(|(needed, scored)| needed.chain(scored))
            .collect()
    }

    /// When the tags of the actor are not those the state asks for.
    fn lacking(&self, at: usize, state: &TreeState) -> Option<String> {
        if !state.groups.is_empty() {
            let query = self.query_of(at).to_string();
            return Some(text(&["!facts.asks(", &query, ")"]));
        }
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
    fn guards(&self, at: usize, state: &TreeState) -> String {
        let mut body = String::new();
        if let Some(refused) = self.lacking(at, state) {
            body.push_str(&text(&[
                "    if ",
                &refused,
                " {\n        return None;\n    }\n",
            ]));
        }
        if state.asks != Check::Always {
            body.push_str(&text(&[
                "    let held = ",
                &read("facts", &state.asks),
                ";\n    if !held {\n        return None;\n    }\n",
            ]));
        }
        if !state.compares.is_empty() {
            body.push_str(&text(&[
                "    let held = ",
                &folded(state),
                ";\n    if !held {\n        return None;\n    }\n",
            ]));
        } else if let Some(need) = state.needs {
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

    /// The states that hold `at` in the tree it belongs to and ask for
    /// something, the outermost first. Those of a tree that runs this one are
    /// active already and are not asked again.
    fn asking_above(&self, at: usize) -> Vec<(usize, &TreeState)> {
        let mut held = Vec::new();
        for above in self.way(at).into_iter().rev() {
            if above != at {
                let state = self.states.get(above).filter(|state| asks_something(state));
                held.extend(state.map(|state| (above, state)));
            }
            // The root of its own tree.
            if self.origins.get(above).is_some_and(|held| held.state == 0) {
                break;
            }
        }
        held.reverse();
        held
    }

    /// The call a rule into `to` makes first, when a state above it asks for
    /// something.
    pub(super) fn call_above(&self, to: usize) -> Option<String> {
        let asked = !self.asking_above(to).is_empty();
        asked.then(|| text(&["above_", &to.to_string(), "(facts).is_some()"]))
    }

    /// For each state a rule goes to, what the states that hold it ask for.
    pub(super) fn above(&self) -> String {
        let rules = self.states.iter().flat_map(|state| &state.rules);
        let targets: BTreeSet<usize> = rules.map(|rule| usize::from(rule.to)).collect();
        let mut out = String::new();
        for to in targets {
            let guards: String = self
                .asking_above(to)
                .into_iter()
                .map(|(at, state)| self.guards(at, state))
                .collect();
            if !guards.is_empty() {
                out.push_str(&text(&[
                    "\nfn above_",
                    &to.to_string(),
                    "(facts: &Facts<'_>) -> Option<()> {\n",
                    &guards,
                    "    Some(())\n}\n",
                ]));
            }
        }
        out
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
            let scores = slice(children.iter().map(|(_, child)| score(&child.score)));
            text(&["    states_core::best(&paths, ", &scores, ")\n"])
        } else {
            let weights = slice(children.iter().map(|(_, child)| child.weight.0.to_string()));
            text(&["    select.weighted(&paths, ", &weights, ")\n"])
        };
        [paths, chosen].concat()
    }
}

/// What a child is worth, as the facts read it.
fn score(score: &TreeScore) -> String {
    match score {
        TreeScore::None => String::from("0.0_f64"),
        TreeScore::Variable(variable) => text(&["facts.value(", &variable.to_string(), ")"]),
        TreeScore::Attribute(row) => text(&["facts.attribute(", &row.to_string(), ")"]),
    }
}

/// Whether entering the state depends on anything.
fn asks_something(state: &TreeState) -> bool {
    !state.requires.is_empty()
        || !state.groups.is_empty()
        || state.asks != Check::Always
        || state.needs.is_some()
        || !state.compares.is_empty()
}

/// Every condition of a state on its variables, folded in order. A variable
/// that reads nothing fails each comparison.
fn folded(state: &TreeState) -> String {
    let fixed = |value: f64| text(&[&value.to_string(), "_f64"]);
    let held = |variable: u16| text(&["facts.value(", &variable.to_string(), ")"]);
    let term = |variable: u16, op: Compare, value: String| {
        let read = held(variable);
        let apart = || text(&["(", &read, " - ", &value, ").abs()"]);
        match op {
            Compare::AtLeast => text(&[&read, " >= ", &value]),
            Compare::More => text(&[&read, " > ", &value]),
            Compare::AtMost => text(&[&read, " <= ", &value]),
            Compare::Less => text(&[&read, " < ", &value]),
            Compare::Equal => text(&[&apart(), " <= 0.0_f64"]),
            Compare::Different => text(&[&apart(), " > 0.0_f64"]),
        }
    };
    let first = state
        .needs
        .map(|need| term(need.variable, Compare::AtLeast, fixed(need.at_least.get())));
    let folded = state.compares.iter().fold(first, |folded, next| {
        let value = match &next.value {
            Amount::Fixed(value) => fixed(value.get()),
            Amount::Variable(other) => held(*other),
            // `states` refuses a cell that was not read before anything is
            // written.
            Amount::Cell(_) => return folded,
        };
        let term = term(next.variable, next.op, value);
        let joined = if next.or { ") || " } else { ") && " };
        Some(match folded {
            Some(folded) => text(&["(", &folded, joined, &term]),
            None => term,
        })
    });
    match folded {
        Some(held) => held,
        None => String::from("true"),
    }
}
