//! The module of one tree.

use super::{Duty, Words, hash};
use crate::dialogue::words::read;
use crate::emit::quoted;
use visual::semantic::{Check, RulePriority, StateTree, TreeRule, TreeState, TreeWhen};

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
fn arms(on: &str, held: Vec<(String, String)>, other: &str) -> String {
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

fn method(signature: &str, body: &str) -> String {
    text(&["    fn ", signature, " {\n", body, "    }\n\n"])
}

struct Tree<'a> {
    states: &'a [TreeState],
    tree: &'a StateTree,
    words: &'a Words<'a>,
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

    /// For each state, the path chosen when it is entered: its own when it is a
    /// leaf, or that of the first child that can be, asking for its tag first.
    fn entries(&self) -> String {
        let mut out = String::new();
        for (at, state) in self.states.iter().enumerate() {
            let asks = state.asks != Check::Always;
            let facts = if state.requires.is_empty() && !asks && self.leaf(at) {
                "_"
            } else {
                "facts"
            };
            let mut body = String::new();
            if !state.requires.is_empty() {
                let tag = Words::number(&self.words.tags, &state.requires);
                body.push_str(&text(&[
                    "    if !facts.has(",
                    &tag.to_string(),
                    ") {\n        return None;\n    }\n",
                ]));
            }
            if asks {
                body.push_str(&text(&[
                    "    let held = ",
                    &read("facts", state.asks),
                    ";\n    if !held {\n        return None;\n    }\n",
                ]));
            }
            if self.leaf(at) {
                body.push_str(&text(&["    Some(P", &at.to_string(), ")\n"]));
            } else {
                let children = self.states.iter().enumerate();
                let children =
                    children.filter(|(_, child)| child.parent.map(usize::from) == Some(at));
                let calls =
                    children.map(|(child, _)| text(&["into_", &child.to_string(), "(facts)"]));
                body.push_str(&text(&["    ", &first_of(calls), "\n"]));
            }
            out.push_str(&text(&[
                "\nfn into_",
                &at.to_string(),
                "(",
                facts,
                ": &Facts<'_>) -> Option<&'static [StateId]> {\n",
                &body,
                "}\n",
            ]));
        }
        out
    }

    fn rule(&self, from: usize, rule: &TreeRule) -> String {
        let depth = self.tree.depth(from).saturating_sub(1).to_string();
        let to = usize::from(rule.to);
        let target = self.tree.depth(to).saturating_sub(1).to_string();
        let (condition, chosen) = match &rule.when {
            TreeWhen::Tick => (None, "go"),
            TreeWhen::After(seconds) => (
                Some(text(&[
                    "select.elapsed(",
                    &depth,
                    ") >= ",
                    &seconds.get().to_string(),
                    "_f64",
                ])),
                "go",
            ),
            TreeWhen::Event(name) => {
                let event = Words::number(&self.words.events, name);
                (
                    Some(text(&[
                        "select.event() == Some(EventId(",
                        &event.to_string(),
                        "))",
                    ])),
                    "go.by_event()",
                )
            }
            TreeWhen::Succeeded => (
                Some(text(&["select.outcome(", &depth, ") == Status::Succeeded"])),
                "go",
            ),
            TreeWhen::Failed => (
                Some(text(&[
                    "matches!(select.outcome(",
                    &depth,
                    "), Status::Failed(_))",
                ])),
                "go",
            ),
        };
        let go = text(&[
            "let Some(go) = into_",
            &to.to_string(),
            "(facts).and_then(|path| select.go(path, ",
            &target,
            ")) {\n",
        ]);
        let guard = condition.map_or_else(String::new, |condition| text(&[&condition, " && "]));
        text(&[
            "    if ",
            &guard,
            &go,
            "        return Some(",
            chosen,
            ");\n    }\n",
        ])
    }

    /// The rules of each state and priority, and which of them each leaf asks:
    /// its own first, then those of what holds it.
    fn rules(&self) -> (String, String) {
        const PRIORITIES: [(RulePriority, &str, &str); 3] = [
            (RulePriority::Critical, "critical", "Critical"),
            (RulePriority::High, "high", "High"),
            (RulePriority::Normal, "normal", "Normal"),
        ];
        let mut functions = String::new();
        for (at, state) in self.states.iter().enumerate() {
            for (priority, word, _) in PRIORITIES {
                let mut rules = state
                    .rules
                    .iter()
                    .filter(|rule| rule.priority == priority)
                    .peekable();
                if rules.peek().is_none() {
                    continue;
                }
                let body: String = rules.map(|rule| self.rule(at, rule)).collect();
                functions.push_str(&text(&[
                    "\nfn rules_",
                    &at.to_string(),
                    "_",
                    word,
                    "(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {\n",
                    &body,
                    "    None\n}\n",
                ]));
            }
        }
        let mut asked = Vec::new();
        for leaf in (0..self.states.len()).filter(|at| self.leaf(*at)) {
            for (priority, word, variant) in PRIORITIES {
                let calls = self.way(leaf).into_iter().rev().filter_map(|at| {
                    let state = self.states.get(at)?;
                    let has = state.rules.iter().any(|rule| rule.priority == priority);
                    has.then(|| text(&["rules_", &at.to_string(), "_", word, "(select, facts)"]))
                });
                let chosen = first_of(calls);
                if chosen.is_empty() {
                    continue;
                }
                let pattern = text(&["(", &leaf.to_string(), ", Priority::", variant, ")"]);
                asked.push((pattern, chosen));
            }
        }
        let body = if asked.is_empty() {
            String::from("        let _ = (priority, select, facts);\n        None\n")
        } else {
            arms("(select.leaf()?.0, priority)", asked, "None")
        };
        (functions, body)
    }

    /// The methods that give back what the tree names.
    fn names(&self, name: &str) -> String {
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
            &text(&["        ", &hash(self.tree).to_string(), "\n"]),
        ));
        for (method_name, list) in [
            ("state_names", &states),
            ("tag_names", &self.words.tags),
            ("event_names", &self.words.events),
            ("task_names", &self.words.tasks),
        ] {
            out.push_str(&method(&text(&[method_name, LIST]), &quote(list)));
        }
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
        out
    }
}

pub(super) fn tree(
    module: &str,
    name: &str,
    held: &StateTree,
    words: &Words<'_>,
    duties: &[Duty],
) -> String {
    let tree = Tree {
        states: &held.states,
        tree: held,
        words,
    };
    let paths = tree.paths();
    let (rules, transition) = tree.rules();
    let entries = tree.entries();
    let (count, enter, tick) = tree.work();
    let mut body = tree.names(name);
    let listed = (0..held.states.len()).filter(|at| tree.leaf(*at));
    let listed = listed.map(|at| (at.to_string(), text(&["Some(P", &at.to_string(), ")"])));
    body.push_str(&method(
        "path(&self, leaf: StateId) -> Option<&'static [StateId]>",
        &arms("leaf.0", listed.collect(), "None"),
    ));
    body.push_str(&method(
        "start(\n        &self,\n        select: &mut Selection<'_, Compiled>,\n        facts: &Facts<'_>,\n    ) -> Option<Move<StateId>>",
        "        into_0(facts).and_then(|path| select.go(path, 0))\n",
    ));
    body.push_str(&method(
        "transition(\n        &self,\n        priority: Priority,\n        select: &mut Selection<'_, Compiled>,\n        facts: &Facts<'_>,\n    ) -> Option<Move<StateId>>",
        &transition,
    ));
    body.push_str(&method("tasks(&self, state: StateId) -> usize", &count));
    if !duties.is_empty() {
        body.push_str(&work::duty(duties));
    }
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
    uses.sort_unstable();
    let acts = duties.iter().any(|duty| duty.said.contains("Action::"));
    let acts = if acts {
        "    use dialogue_core::Action;\n"
    } else {
        ""
    };
    let body = body.trim_end().to_owned();
    text(&[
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
        "}\n\n",
    ])
}
