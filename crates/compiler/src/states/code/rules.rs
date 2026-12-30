//! The rules of each state as functions, and which of them each leaf asks.

use super::{Tree, arms, first_of, text};
use crate::origin::PartKind;
use crate::states::Words;
use crate::states::parts::part;
use visual::semantic::{RulePriority, TreeRule, TreeWhen};

/// The rule functions of a tree and the bodies that ask them.
pub(super) struct Rules {
    pub(super) functions: String,
    pub(super) transition: String,
    /// Only a tree with a rule followed at once has one.
    pub(super) immediate: Option<String>,
}

const PRIORITIES: [(RulePriority, &str, &str); 3] = [
    (RulePriority::Critical, "critical", "Critical"),
    (RulePriority::High, "high", "High"),
    (RulePriority::Normal, "normal", "Normal"),
];

/// Which rules a function holds: the ones asked every tick, or the ones
/// followed at once, and the name their functions start with.
#[derive(Clone, Copy)]
struct Kind {
    at_once: bool,
    prefix: &'static str,
}

const ASKED: Kind = Kind {
    at_once: false,
    prefix: "rules_",
};
const AT_ONCE: Kind = Kind {
    at_once: true,
    prefix: "at_once_",
};

impl Kind {
    fn holds(self, rule: &TreeRule) -> bool {
        (rule.when == TreeWhen::Now) == self.at_once
    }
}

impl Tree<'_> {
    fn rule(&self, from: usize, rule: &TreeRule) -> String {
        let depth = self.tree.depth(from).saturating_sub(1).to_string();
        let to = usize::from(rule.to);
        let target = self.tree.depth(to).saturating_sub(1).to_string();
        let (condition, chosen) = match &rule.when {
            TreeWhen::Tick | TreeWhen::Now => (None, "go"),
            // `states` refuses a cell that was not read before anything is written.
            TreeWhen::AfterCell(_) => (None, "go"),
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
        let reach = if rule.reselect {
            ".and_then(|path| select.again(path, "
        } else {
            ".and_then(|path| select.go(path, "
        };
        let go = text(&[
            "let Some(go) = ",
            &self.call_into(to),
            reach,
            &target,
            ")) {\n",
        ]);
        // Asked before the path is chosen, so a refused rule draws nothing.
        let guard: String = condition
            .into_iter()
            .chain(self.call_above(to))
            .map(|asked| text(&[&asked, " && "]))
            .collect();
        text(&[
            "    if ",
            &guard,
            &go,
            "        return Some(",
            chosen,
            ");\n    }\n",
        ])
    }

    /// One function per state and priority that has rules of this kind.
    fn functions(&self, kind: Kind) -> String {
        let mut functions = String::new();
        for (at, state) in self.states.iter().enumerate() {
            for (priority, word, _) in PRIORITIES {
                let mut rules = state
                    .rules
                    .iter()
                    .enumerate()
                    .filter(|(_, rule)| rule.priority == priority && kind.holds(rule))
                    .peekable();
                if rules.peek().is_none() {
                    continue;
                }
                let body: String = rules
                    .map(|(slot, rule)| part(PartKind::Rule, at, slot, &self.rule(at, rule)))
                    .collect();
                functions.push_str(&text(&[
                    "\nfn ",
                    kind.prefix,
                    &at.to_string(),
                    "_",
                    word,
                    "(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {\n",
                    &body,
                    "    None\n}\n",
                ]));
            }
        }
        functions
    }

    /// The calls a leaf makes at this priority: its own rules first, then those
    /// of what holds it.
    fn calls(&self, leaf: usize, priority: (RulePriority, &str), kind: Kind) -> Vec<String> {
        let (priority, word) = priority;
        let way = self.way(leaf).into_iter().rev();
        way.filter_map(|at| {
            let state = self.states.get(at)?;
            let has = state
                .rules
                .iter()
                .any(|rule| rule.priority == priority && kind.holds(rule));
            has.then(|| text(&[kind.prefix, &at.to_string(), "_", word, "(select, facts)"]))
        })
        .collect()
    }

    pub(super) fn rules(&self) -> Rules {
        let leaves: Vec<usize> = (0..self.states.len()).filter(|at| self.leaf(*at)).collect();
        let mut asked = Vec::new();
        let mut followed = Vec::new();
        for leaf in &leaves {
            let mut at_once = Vec::new();
            for (priority, word, variant) in PRIORITIES {
                let chosen = first_of(self.calls(*leaf, (priority, word), ASKED).into_iter());
                if !chosen.is_empty() {
                    let pattern = text(&["(", &leaf.to_string(), ", Priority::", variant, ")"]);
                    asked.push((pattern, chosen));
                }
                at_once.extend(self.calls(*leaf, (priority, word), AT_ONCE));
            }
            if !at_once.is_empty() {
                followed.push((leaf.to_string(), first_of(at_once.into_iter())));
            }
        }
        let transition = if asked.is_empty() {
            String::from("        let _ = (priority, select, facts);\n        None\n")
        } else {
            arms("(select.leaf()?.0, priority)", asked, "None")
        };
        let immediate = (!followed.is_empty()).then(|| arms("select.leaf()?.0", followed, "None"));
        Rules {
            functions: [self.functions(ASKED), self.functions(AT_ONCE)].concat(),
            transition,
            immediate,
        }
    }
}
