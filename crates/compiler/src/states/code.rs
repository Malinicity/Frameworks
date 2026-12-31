//! The module of one tree.

use super::expand::{Expanded, Source};
use super::parts::{self, Line};
use super::{Duty, Mark, Marked, Named, Words, hash};
use crate::emit::quoted;
use crate::origin::{Part, PartKind};
use visual::semantic::{StateTree, TreeState, TreeValue};

mod asks;
mod entries;
mod reads;
mod rules;
mod work;

fn text(parts: &[&str]) -> String {
    parts.concat()
}

fn id(at: usize) -> String {
    text(&["StateId(", &at.to_string(), ")"])
}

/// A list of numbers or names as a slice literal.
fn slice(items: impl Iterator<Item = String>) -> String {
    let items: Vec<String> = items.collect();
    text(&["&[", &items.join(", "), "]"])
}

/// A `match` on the state, with these arms and what every other state gives.
pub(super) fn arms(on: &str, held: Vec<(String, String)>, other: &str) -> String {
    if let ([(pattern, body)], "{}") = (held.as_slice(), other) {
        return text(&["        if ", on, " == ", pattern, " ", body, "\n"]);
    }
    let mut out = text(&["        match ", on, " {\n"]);
    for (pattern, value) in held {
        out.push_str(&text(&["            ", &pattern, " => ", &value, ",\n"]));
    }
    out.push_str(&text(&["            _ => ", other, ",\n        }\n"]));
    out
}

/// The first of these calls that gives something.
fn first_of(calls: impl Iterator<Item = String>) -> String {
    let mut chosen = String::new();
    for call in calls {
        if chosen.is_empty() {
            chosen = call;
        } else {
            chosen.push_str(&text(&[".or_else(|| ", &call, ")"]));
        }
    }
    chosen
}

/// A number as an f64 literal.
fn literal_number(number: visual::graph::Float) -> String {
    text(&[&number.get().to_string(), "_f64"])
}

/// A variable's value as the runtime writes it.
fn literal(value: &TreeValue) -> String {
    match value {
        TreeValue::Flag(value) => text(&["Value::Flag(", &value.to_string(), ")"]),
        TreeValue::Whole(value) => text(&["Value::Whole(", &value.to_string(), "_i64)"]),
        // What a watch has not seen yet is this far and this long ago.
        TreeValue::Number(value) if value.get() >= f64::MAX => {
            String::from("Value::Number(f64::MAX)")
        }
        TreeValue::Number(value) => text(&["Value::Number(", &value.get().to_string(), "_f64)"]),
        TreeValue::Place => String::from("Value::Place([0.0_f64; 3])"),
        TreeValue::Actor => String::from("Value::Actor(None)"),
        // Never read: the game is asked instead.
        TreeValue::Attribute(_)
        | TreeValue::Ratio(..)
        | TreeValue::Items(_)
        | TreeValue::Ready(_)
        | TreeValue::Distance(_) => String::from("Value::Number(0.0_f64)"),
    }
}

pub(super) fn method(signature: &str, body: &str) -> String {
    text(&["    fn ", signature, " {\n", body, "    }\n\n"])
}

struct Tree<'a> {
    states: &'a [TreeState],
    tree: &'a StateTree,
    words: &'a Words<'a>,
    /// The variables that start over when the state at the index is entered.
    fresh: &'a [(usize, Vec<u16>)],
    /// For each state, the tree it comes from and its place there.
    origins: &'a [Source],
}

impl Tree<'_> {
    fn leaf(&self, at: usize) -> bool {
        !self
            .states
            .iter()
            .any(|state| state.parent.map(usize::from) == Some(at))
    }

    /// The states from the root to `at`.
    fn way(&self, at: usize) -> Vec<usize> {
        let mut way = Vec::new();
        let mut next = Some(at);
        while let Some(at) = next.filter(|_| way.len() <= self.states.len()) {
            way.push(at);
            next = self
                .states
                .get(at)
                .and_then(|state| state.parent)
                .map(usize::from);
        }
        way.reverse();
        way
    }

    fn paths(&self) -> String {
        let mut out = String::new();
        for at in (0..self.states.len()).filter(|at| self.leaf(*at)) {
            let way = self.way(at);
            let listed = slice(way.iter().map(|at| id(*at)));
            out.push_str(&text(&[
                "const P",
                &at.to_string(),
                ": &[StateId] = ",
                &listed,
                ";\n",
            ]));
        }
        out
    }

    /// The methods that give back what the tree names.
    fn names(&self, name: &str, saved: u64) -> String {
        const LIST: &str = "(&self) -> &'static [&'static str]";
        let quote = |names: &[&str]| {
            text(&[
                "        ",
                &slice(names.iter().map(|name| quoted(name))),
                "\n",
            ])
        };
        let states: Vec<&str> = self.states.iter().map(|state| &*state.name).collect();
        let mut out = method(
            "name(&self) -> &'static str",
            &text(&["        ", &quoted(name), "\n"]),
        );
        out.push_str(&method(
            "hash(&self) -> u64",
            &text(&["        ", &saved.to_string(), "\n"]),
        ));
        for (method_name, list) in [
            ("state_names", &states),
            ("tag_names", &self.words.tags),
            ("event_names", &self.words.events),
            ("task_names", &self.words.tasks),
        ] {
            out.push_str(&method(&text(&[method_name, LIST]), &quote(list)));
        }
        if !self.tree.variables.is_empty() {
            let declared =
                self.tree.variables.iter().map(|held| {
                    text(&["(", &quoted(&held.name), ", ", &literal(&held.start), ")"])
                });
            out.push_str(&method(
                "variables(&self) -> &'static [(&'static str, Value)]",
                &text(&["        ", &slice(declared), "\n"]),
            ));
        }
        out.push_str(&self.derived());
        out.push_str(&self.conditions_read());
        let held = self.states.iter().enumerate().filter_map(|(at, state)| {
            let tags = state
                .tags
                .iter()
                .map(|tag| Words::number(&self.words.tags, tag).to_string());
            (!state.tags.is_empty()).then(|| (at.to_string(), slice(tags)))
        });
        let held: Vec<(String, String)> = held.collect();
        let body = if held.is_empty() {
            String::from("        let _ = state;\n        &[]\n")
        } else {
            arms("state.0", held, "&[]")
        };
        out.push_str(&method(
            "held(&self, state: StateId) -> &'static [u16]",
            &body,
        ));
        out.push_str(&self.scoped());
        out
    }
}

pub(super) fn tree(
    module: &str,
    name: &str,
    expanded: &Expanded,
    words: &Words<'_>,
    named: &Named<'_>,
    duties: &[Duty],
) -> (String, Vec<Mark>) {
    let held = &expanded.tree;
    let tree = Tree {
        states: &held.states,
        tree: held,
        words,
        fresh: &expanded.fresh,
        origins: &expanded.origins,
    };
    let paths = tree.paths();
    let rules::Rules {
        functions: rules,
        transition,
        immediate,
    } = tree.rules();
    let entries = [tree.entries(), tree.above()].concat();
    let (count, enter, tick) = tree.work();
    let mut body = tree.names(name, hash(held, &expanded.identities, named));
    let listed = (0..held.states.len()).filter(|at| tree.leaf(*at));
    let listed = listed.map(|at| (at.to_string(), text(&["Some(P", &at.to_string(), ")"])));
    body.push_str(&method(
        "path(&self, leaf: StateId) -> Option<&'static [StateId]>",
        &arms("leaf.0", listed.collect(), "None"),
    ));
    body.push_str(&method(
        "start(\n        &self,\n        select: &mut Selection<'_, Compiled>,\n        facts: &Facts<'_>,\n    ) -> Option<Move<StateId>>",
        &text(&[
            "        ",
            &tree.call_into(0),
            ".and_then(|path| select.go(path, 0))\n",
        ]),
    ));
    body.push_str(&method(
        "transition(\n        &self,\n        priority: Priority,\n        select: &mut Selection<'_, Compiled>,\n        facts: &Facts<'_>,\n    ) -> Option<Move<StateId>>",
        &transition,
    ));
    if let Some(immediate) = immediate {
        body.push_str(&method(
            "immediate(\n        &self,\n        select: &mut Selection<'_, Compiled>,\n        facts: &Facts<'_>,\n    ) -> Option<Move<StateId>>",
            &immediate,
        ));
    }
    body.push_str(&method("tasks(&self, state: StateId) -> usize", &count));
    if !duties.is_empty() {
        body.push_str(&work::duty(duties));
    }
    body.push_str(&work::numbers(&held.states));
    body.push_str(&method(
        "enter(&self, state: StateId, board: &mut Board)",
        &enter,
    ));
    body.push_str(&method(
        "tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board)",
        &tick,
    ));
    let mut uses = vec![
        "Board", "Compiled", "Facts", "Failed", "Level", "Move", "Priority",
    ];
    uses.extend(["Selection", "StateId", "TreeCode"]);
    if !words.events.is_empty() {
        uses.push("EventId");
    }
    if body.contains("Status::") || rules.contains("Status::") {
        uses.push("Status");
    }
    if !duties.is_empty() {
        uses.push("Duty");
    }
    if duties.iter().any(|duty| duty.said.contains("Sight {")) {
        uses.push("Sight");
    }
    if body.contains("Value::") {
        uses.push("Value");
    }
    if body.contains("-> Reads") {
        uses.push("Reads");
    }
    if body.contains("Derived::") {
        uses.push("Derived");
    }
    if body.contains("TagAsks") {
        uses.extend(["Operator", "TagAsks"]);
    }
    uses.sort_unstable();
    let acts = duties.iter().any(|duty| duty.said.contains("Action::"));
    let acts = if acts {
        "    use dialogue_core::Action;\n"
    } else {
        ""
    };
    let body = body.trim_end().to_owned();
    let written = text(&[
        "pub mod ",
        module,
        " {\n",
        acts,
        "    use states_core::{",
        &uses.join(", "),
        "};\n\n",
        &paths,
        "\npub struct Tree;\n\nimpl TreeCode for Tree {\n",
        &body,
        "\n}\n",
        &entries,
        &rules,
    ]);
    let (mut out, lines) = parts::cut(&written);
    let mut marks = stood_for(lines, expanded);
    marks.extend(reached(&mut out, expanded));
    out.push_str("}\n\n");
    (out, marks)
}

/// What each line of a rule or a task was written for, as the tree it comes
/// from says it.
fn stood_for(lines: Vec<Line>, expanded: &Expanded) -> Vec<Mark> {
    let found = lines.into_iter().filter_map(|line| {
        let source = expanded.origins.get(line.owner)?;
        let identities = match line.kind {
            PartKind::Rule => &source.rules,
            PartKind::Task => &source.tasks,
            // No query test is written in a tree.
            PartKind::Test => return None,
        };
        Some(Mark {
            at: line.at,
            tree: source.tree,
            what: Marked::Part(Part {
                kind: line.kind,
                // A tree that was never numbered has no identities.
                id: identities.get(line.place).map_or(0, |id| *id),
                state: source.state,
                at: u16::try_from(line.place).ok()?,
            }),
        })
    });
    found.collect()
}

/// Write the line every state runs as it is entered, where a debugger stops.
/// Only a Debug build has it: a Release build neither calls nor holds it.
fn reached(out: &mut String, expanded: &Expanded) -> Vec<Mark> {
    // A tree of one state has nothing to match.
    let only = expanded.origins.len() == 1;
    out.push_str("\n#[cfg(debug_assertions)]\n");
    out.push_str(if reads::any(&expanded.tree) {
        "fn reached(state: StateId, board: &Board) {\n"
    } else {
        "fn reached(state: StateId) {\n"
    });
    out.push_str(&reads::locals(expanded));
    out.push_str(if only { "" } else { "    match state.0 {\n" });
    let mut marks = Vec::with_capacity(expanded.origins.len());
    for (at, source) in expanded.origins.iter().enumerate() {
        let at = at.to_string();
        let opens = if only {
            "    if state.0 == "
        } else {
            "        "
        };
        let arrow = if only { " {\n" } else { " => {\n" };
        out.push_str(&text(&[opens, &at, arrow, "            "]));
        let start = out.len();
        out.push_str(&text(&[
            "let _ = core::hint::black_box(",
            &at,
            "_u16);\n        }\n",
        ]));
        marks.push(Mark {
            at: start..start + "let _".len(),
            tree: source.tree,
            what: Marked::State {
                state: source.state,
                name: source.name.clone(),
                reads: reads::offered(expanded, &source.variables),
            },
        });
    }
    out.push_str(if only {
        "}\n"
    } else {
        "        _ => {}\n    }\n}\n"
    });
    marks
}
