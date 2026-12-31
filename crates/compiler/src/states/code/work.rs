//! `tasks`, `enter`, `tick` and `duty`: what each state has to do.

use super::{Tree, arms, id, method, slice, text};
use crate::origin::PartKind;
use crate::states::parts::part;
use crate::states::{Duty, Words};
use visual::graph::Float;
use visual::semantic::{Amount, Check, TreeState, TreeTask, TreeValue, Watch};

/// A task that writes its variable and succeeds.
fn writing(need: &str, slot: &str, write: &str) -> String {
    text(&[
        "                level.",
        need,
        "(",
        slot,
        ", || {\n                    ",
        write,
        ";\n                    Status::Succeeded\n                });\n",
    ])
}

/// A task somebody else answers: it stands where the board says.
fn awaited(need: &str, at: usize, slot: &str) -> String {
    text(&[
        "                let said = board.status(",
        &id(at),
        ", ",
        slot,
        ");\n                level.",
        need,
        "(",
        slot,
        ", || said);\n",
    ])
}

/// A task that has its look asked again while its state runs, and counts the
/// seconds since one last found something.
fn watching(need: &str, at: usize, slot: &str, watch: &Watch) -> String {
    // `states` refuses a cell that was not read before this.
    let Amount::Fixed(every) = watch.every else {
        return String::new();
    };
    let counted = watch.unseen.map_or_else(String::new, |unseen| {
        text(&[
            "                board.add(",
            &unseen.to_string(),
            ", Value::Number(f64::MAX), level.delta());\n",
        ])
    });
    text(&[
        "                if level.every(",
        &every.get().to_string(),
        "_f64) {\n                    board.ask_again(",
        &id(at),
        ", ",
        slot,
        ");\n                }\n",
        &counted,
        &awaited(need, at, slot),
    ])
}

/// The `duty` of a tree that asks another system for something.
pub(super) fn duty(duties: &[Duty]) -> String {
    let said = duties.iter().map(|duty| {
        let (state, slot) = (duty.state.to_string(), duty.slot.to_string());
        let place = text(&["(", &state, ", ", &slot, ")"]);
        (
            place,
            part(PartKind::Task, duty.state, duty.slot, &duty.said),
        )
    });
    method(
        "duty(&self, state: StateId, task: u8) -> Option<Duty>",
        &arms("(state.0, task)", said.collect(), "None"),
    )
}

/// `task_numbers` of a tree with a game task that is told something.
pub(super) fn numbers(states: &[TreeState]) -> String {
    let mut held = Vec::new();
    for (at, state) in states.iter().enumerate() {
        for (slot, task) in state.tasks.iter().enumerate() {
            let TreeTask::Game(game) = task else {
                continue;
            };
            // `states` refuses a cell that was not read before this.
            let numbers = game.values.iter().filter_map(|value| match value {
                Amount::Fixed(value) => Some(text(&[&value.get().to_string(), "_f64"])),
                // A tree admits no task told a variable.
                Amount::Cell(_) | Amount::Variable(_) => None,
            });
            let numbers: Vec<String> = numbers.collect();
            if !numbers.is_empty() {
                let place = text(&["(", &at.to_string(), ", ", &slot.to_string(), ")"]);
                held.push((place, slice(numbers.into_iter())));
            }
        }
    }
    if held.is_empty() {
        return String::new();
    }
    method(
        "task_numbers(&self, state: StateId, task: u8) -> &'static [f64]",
        &arms("(state.0, task)", held, "&[]"),
    )
}

impl Tree<'_> {
    /// `derived` of a tree that reads values from the game, else nothing.
    pub(super) fn derived(&self) -> String {
        let read = (0u16..).zip(&self.tree.variables);
        let read = read.filter_map(|(at, variable)| {
            let source = match &variable.start {
                TreeValue::Attribute(row) => ["Attribute(", &row.to_string(), ")"].concat(),
                TreeValue::Items(row) => ["Items(", &row.to_string(), ")"].concat(),
                TreeValue::Ready(row) => ["Ready(", &row.to_string(), ")"].concat(),
                TreeValue::Distance(to) => ["Distance(", &to.to_string(), ")"].concat(),
                TreeValue::Ratio(of, over) => {
                    ["Ratio(", &of.to_string(), ", ", &over.to_string(), ")"].concat()
                }
                _ => return None,
            };
            Some(text(&["(", &at.to_string(), ", Derived::", &source, ")"]))
        });
        let read: Vec<String> = read.collect();
        if read.is_empty() {
            return String::new();
        }
        method(
            "derived(&self) -> &'static [(u16, Derived)]",
            &text(&["        &[", &read.join(", "), "]\n"]),
        )
    }

    /// `conditions_read`: whether the states ask about an item or a quest.
    pub(super) fn conditions_read(&self) -> String {
        let mut asked = self.states.iter().map(|state| &state.asks);
        let items = asked.any(|check| matches!(check, Check::Item { .. }));
        let mut asked = self.states.iter().map(|state| &state.asks);
        let quests = asked.any(|check| matches!(check, Check::Quest { .. }));
        let (items, quests) = (items.to_string(), quests.to_string());
        method(
            "conditions_read(&self) -> Reads",
            &text(&[
                "        Reads {\n            items: ",
                &items,
                ",\n            quests: ",
                &quests,
                ",\n        }\n",
            ]),
        )
    }

    /// What writes `value` into the variable at `at`, adding it or not.
    fn write(&self, at: u16, add: bool, value: Float) -> String {
        let number = [value.get().to_string(), String::from("_f64")].concat();
        let (typed, value) = (value, value.get());
        let at_text = at.to_string();
        let start = match self.tree.variables.get(usize::from(at)) {
            Some(held) => held.start.clone(),
            None => TreeValue::Place,
        };
        if add {
            let start = super::literal(&start);
            return text(&["board.add(", &at_text, ", ", &start, ", ", &number, ")"]);
        }
        let written = match start {
            TreeValue::Flag(_) => TreeValue::Flag(value != 0.0),
            TreeValue::Whole(_) => TreeValue::Whole(value as i64),
            _ => TreeValue::Number(typed),
        };
        text(&["board.put(", &at_text, ", ", &super::literal(&written), ")"])
    }

    /// What a call puts back to its start as it is entered.
    fn starting_over(&self, at: usize) -> String {
        let held = self.fresh.iter().filter(|(root, _)| *root == at);
        let puts = held
            .flat_map(|(_, variables)| variables)
            .filter_map(|variable| {
                let start = &self.tree.variables.get(usize::from(*variable))?.start;
                let place = variable.to_string();
                let start = super::literal(start);
                Some(text(&[
                    "                board.put(",
                    &place,
                    ", ",
                    &start,
                    ");\n",
                ]))
            });
        puts.collect()
    }

    /// `tasks`, `enter` and `tick`.
    pub(super) fn work(&self) -> (String, String, String) {
        let (mut counts, mut enters, mut ticks) = (Vec::new(), Vec::new(), Vec::new());
        for (at, state) in self.states.iter().enumerate() {
            let mut opened = self.starting_over(at);
            if state.tasks.is_empty() {
                if !opened.is_empty() {
                    enters.push((at.to_string(), text(&["{\n", &opened, "            }"])));
                }
                continue;
            }
            counts.push((at.to_string(), state.tasks.len().to_string()));
            let mut run = String::new();
            for (slot, task) in state.tasks.iter().enumerate() {
                let need = if state.is_optional(slot) {
                    "optional"
                } else {
                    "required"
                };
                let (place, slot) = (slot, slot.to_string());
                let marked = |written: String| part(PartKind::Task, at, place, &written);
                match task {
                    TreeTask::Game(game) => {
                        let name = Words::number(&self.words.tasks, &game.name).to_string();
                        opened.push_str(&marked(text(&[
                            "                board.open(",
                            &id(at),
                            ", ",
                            &slot,
                            ", ",
                            &name,
                            ");\n",
                        ])));
                        run.push_str(&marked(awaited(need, at, &slot)));
                    }
                    TreeTask::Do(_)
                    | TreeTask::Talk(_)
                    | TreeTask::Query(..)
                    | TreeTask::Watch(_)
                    | TreeTask::Aim { .. } => {
                        opened.push_str(&marked(text(&[
                            "                board.open_duty(",
                            &id(at),
                            ", ",
                            &slot,
                            ");\n",
                        ])));
                        let ran = match task {
                            TreeTask::Watch(watch) => watching(need, at, &slot, watch),
                            _ => awaited(need, at, &slot),
                        };
                        run.push_str(&marked(ran));
                    }
                    TreeTask::Write {
                        variable,
                        add,
                        value,
                    } => {
                        let write = self.write(*variable, *add, *value);
                        run.push_str(&marked(writing(need, &slot, &write)));
                    }
                    // `states` refuses a cell that was not read before this.
                    TreeTask::WaitFor(_) => {}
                    TreeTask::WaitAbout(wait, spread) => {
                        // `states` refuses a cell that was not read before this.
                        if let (Amount::Fixed(wait), Amount::Fixed(spread)) = (wait, spread) {
                            run.push_str(&marked(text(&[
                                "                let over = level.elapsed() >= level.about(",
                                &slot,
                                ", ",
                                &wait.get().to_string(),
                                "_f64, ",
                                &spread.get().to_string(),
                                "_f64);\n                level.",
                                need,
                                "(",
                                &slot,
                                ", || if over { Status::Succeeded } else { Status::Running });\n",
                            ])));
                        }
                    }
                    TreeTask::Wait(seconds) => run.push_str(&marked(text(&[
                        "                let over = level.elapsed() >= ",
                        &seconds.get().to_string(),
                        "_f64;\n                level.",
                        need,
                        "(",
                        &slot,
                        ", || if over { Status::Succeeded } else { Status::Running });\n",
                    ]))),
                }
            }
            if !opened.is_empty() {
                let body = text(&["{\n", &opened, "            }"]);
                enters.push((at.to_string(), body));
            }
            ticks.push((at.to_string(), text(&["{\n", &run, "            }"])));
        }
        let count = if counts.is_empty() {
            String::from("        let _ = state;\n        0\n")
        } else {
            arms("state.0", counts, "0")
        };
        let uses_board = ticks.iter().any(|(_, body)| body.contains("board"));
        // A Release build does not call `reached`, so nothing else may use
        // what it is given.
        let opening = if enters.is_empty() {
            String::from("        let _ = (state, board);\n")
        } else {
            arms("state.0", enters, "{}")
        };
        let reached = if super::reads::any(self.tree) {
            "        #[cfg(debug_assertions)]\n        reached(state, board);\n"
        } else {
            "        #[cfg(debug_assertions)]\n        reached(state);\n"
        };
        let enter = [String::from(reached), opening].concat();
        let tick = if ticks.is_empty() {
            String::from("        let _ = (state, level, board);\n")
        } else if !uses_board {
            // Only waits: nothing is asked of the board.
            [
                String::from("        let _ = board;\n"),
                arms("state.0", ticks, "{}"),
            ]
            .concat()
        } else {
            arms("state.0", ticks, "{}")
        };
        (count, enter, tick)
    }
}
