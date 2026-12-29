//! The numbers a dialogue keeps: the counters the game saves for good, and the numbers of
//! one conversation, whose slots it shares with what the player types.

use super::{File, put};
use crate::written::Wrong;
use std::collections::BTreeSet;
use visual::graph::SymbolId;
use visual::semantic::{Act, Beat, Check, Dialogue};

const BOTH: &str =
    "A conversation uses one slot as typed text and as a number; give the number another slot";

/// Whether the act changes a number, which the dialogue does itself instead of asking the game.
pub(super) const fn on_number(act: &Act) -> bool {
    matches!(
        act,
        Act::Count(_) | Act::SetNumber { .. } | Act::AddNumber { .. }
    )
}

/// The slots a dialogue sets, adds to or asks.
fn numbered(held: &Dialogue) -> impl Iterator<Item = u32> {
    let slot = |check: &Check| match check {
        Check::Number { key, .. } => Some(*key),
        _ => None,
    };
    held.beats.iter().flat_map(move |beat| match beat {
        Beat::Do {
            act: Act::SetNumber { key, .. } | Act::AddNumber { key, .. },
            ..
        } => vec![*key],
        Beat::Branch { checks, .. } => checks.iter().filter_map(slot).collect(),
        Beat::Offer { options } => options
            .iter()
            .flat_map(|offer| offer.shown.iter().chain(&offer.usable))
            .filter_map(slot)
            .collect(),
        _ => Vec::new(),
    })
}

/// For each dialogue, the numbers of a conversation that begins with it: its own and those of
/// every dialogue it calls, which share its session. A slot that conversation also types into
/// is refused.
pub(super) fn slots(found: &[(SymbolId, &str, &Dialogue)]) -> Result<Vec<BTreeSet<u32>>, Wrong> {
    let at = |id| found.iter().position(|(held, ..)| *held == id);
    let mut out = Vec::with_capacity(found.len());
    for root in 0..found.len() {
        let mut reached = BTreeSet::new();
        let mut next = vec![root];
        let mut numbers = BTreeSet::new();
        while let Some(index) = next.pop() {
            let Some((_, _, held)) = found.get(index) else {
                continue;
            };
            if !reached.insert(index) {
                continue;
            }
            numbers.extend(numbered(held));
            next.extend(held.beats.iter().filter_map(|beat| match beat {
                Beat::Call { dialogue, .. } => dialogue.and_then(at),
                _ => None,
            }));
        }
        for (id, _, held) in reached.iter().filter_map(|index| found.get(*index)) {
            let typed = held.beats.iter().position(|beat| {
                matches!(beat, Beat::Ask { into, .. } if numbers.contains(&u32::from(*into)))
            });
            if let Some(beat) = typed {
                return Err(Wrong::beat(BOTH, *id, beat));
            }
        }
        out.push(numbers);
    }
    Ok(out)
}

impl File {
    /// What a turn does before it starts: a number never set holds zero.
    pub(super) fn declared(&mut self, index: usize) -> String {
        let Some(numbers) = self.numbers.get(index).filter(|held| !held.is_empty()) else {
            return String::new();
        };
        let numbers: Vec<String> = numbers.iter().map(u32::to_string).collect();
        self.uses.extend(["DialogueError", "Step", "Value"]);
        let declare = |number: &str| {
            [
                "if let Err(error) = cx.session.declare(",
                number,
                ", Value::Int(0)) {\n            return Step::Failed(DialogueError::Value(error));\n        }",
            ]
            .concat()
        };
        // A loop over one element is not written: it would read as a mistake.
        if let [one] = numbers.as_slice() {
            return ["        ", &declare(one), "\n"].concat();
        }
        let each = declare("number").replace('\n', "\n    ");
        let numbers = numbers.join(", ");
        [
            "        for number in [",
            &numbers,
            "] {\n            ",
            &each,
            "\n        }\n",
        ]
        .concat()
    }

    /// Notes what conditions that are written need in scope.
    pub(super) fn needs(&mut self, checks: &[Check]) {
        if checks
            .iter()
            .any(|check| matches!(check, Check::Number { .. }))
        {
            self.uses.extend(["Value", "VarId"]);
        }
    }

    /// The arm of an act on a number, which leads to the state `next`.
    pub(super) fn number(&mut self, arms: &mut String, act: &Act, next: &str) {
        let n = act.key().to_string();
        let count = act
            .count()
            .map_or_else(String::new, |held| held.to_string());
        match act {
            Act::Count(_) => put(
                arms,
                &[
                    "{\n                    let seen = match cx.memory.declare(",
                    &n,
                    ", Value::Int(0)).and_then(|()| cx.memory.get(",
                    &n,
                    ")) {\n                        Ok(Value::Int(seen)) => seen,\n                        Ok(_) => {\n                            return Step::Failed(DialogueError::Value(ValueError::Type));\n                        }\n                        Err(error) => return Step::Failed(DialogueError::Value(error)),\n                    };\n                    let Some(next) = seen.checked_add(1) else {\n                        return Step::Failed(DialogueError::CounterOverflow);\n                    };\n                    if let Err(error) = cx.memory.set(",
                    &n,
                    ", Value::Int(next)) {\n                        return Step::Failed(DialogueError::Value(error));\n                    }\n                    state = ",
                    next,
                    ";\n                }\n",
                ],
            ),
            Act::SetNumber { .. } => {
                self.uses.insert("VarId");
                put(
                    arms,
                    &[
                        "{\n                    if let Err(error) = cx.session.set(cx.memory, VarId::Session(",
                        &n,
                        "), Value::Int(",
                        &count,
                        ")) {\n                        return Step::Failed(DialogueError::Value(error));\n                    }\n                    state = ",
                        next,
                        ";\n                }\n",
                    ],
                );
            }
            _ => {
                self.uses.insert("VarId");
                put(
                    arms,
                    &[
                        "{\n                    let held = match cx.session.get(cx.memory, VarId::Session(",
                        &n,
                        ")) {\n                        Ok(Value::Int(held)) => held,\n                        Ok(_) => {\n                            return Step::Failed(DialogueError::Value(ValueError::Type));\n                        }\n                        Err(error) => return Step::Failed(DialogueError::Value(error)),\n                    };\n                    let Some(next) = held.checked_add(",
                        &count,
                        ") else {\n                        return Step::Failed(DialogueError::CounterOverflow);\n                    };\n                    if let Err(error) = cx.session.set(cx.memory, VarId::Session(",
                        &n,
                        "), Value::Int(next)) {\n                        return Step::Failed(DialogueError::Value(error));\n                    }\n                    state = ",
                        next,
                        ";\n                }\n",
                    ],
                );
            }
        }
        self.uses.extend(["Value", "Step"]);
        if !matches!(act, Act::SetNumber { .. }) {
            self.uses.insert("ValueError");
        }
    }
}
