//! `tasks`, `enter`, `tick` and `duty`: what each state has to do.

use super::{Tree, arms, id, method, text};
use crate::states::{Duty, Words};
use visual::semantic::TreeTask;

/// A task somebody else answers: it stands where the board says.
fn awaited(at: usize, slot: &str) -> String {
    text(&[
        "                let said = board.status(",
        &id(at),
        ", ",
        slot,
        ");\n                level.required(",
        slot,
        ", || said);\n",
    ])
}

/// The `duty` of a tree that asks another system for something.
pub(super) fn duty(duties: &[Duty]) -> String {
    let said = duties.iter().map(|duty| {
        let (state, slot) = (duty.state.to_string(), duty.slot.to_string());
        let place = text(&["(", &state, ", ", &slot, ")"]);
        (place, duty.said.clone())
    });
    method(
        "duty(&self, state: StateId, task: u8) -> Option<Duty>",
        &arms("(state.0, task)", said.collect(), "None"),
    )
}

impl Tree<'_> {
    /// `tasks`, `enter` and `tick`.
    pub(super) fn work(&self) -> (String, String, String) {
        let (mut counts, mut enters, mut ticks) = (Vec::new(), Vec::new(), Vec::new());
        for (at, state) in self.states.iter().enumerate() {
            if state.tasks.is_empty() {
                continue;
            }
            counts.push((at.to_string(), state.tasks.len().to_string()));
            let (mut opened, mut run) = (String::new(), String::new());
            for (slot, task) in state.tasks.iter().enumerate() {
                let slot = slot.to_string();
                match task {
                    TreeTask::Game(name) => {
                        let name = Words::number(&self.words.tasks, name).to_string();
                        opened.push_str(&text(&[
                            "                board.open(",
                            &id(at),
                            ", ",
                            &slot,
                            ", ",
                            &name,
                            ");\n",
                        ]));
                        run.push_str(&awaited(at, &slot));
                    }
                    TreeTask::Do(_) | TreeTask::Talk(_) => {
                        opened.push_str(&text(&[
                            "                board.open_duty(",
                            &id(at),
                            ", ",
                            &slot,
                            ");\n",
                        ]));
                        run.push_str(&awaited(at, &slot));
                    }
                    TreeTask::Wait(seconds) => run.push_str(&text(&[
                        "                let over = level.elapsed() >= ",
                        &seconds.get().to_string(),
                        "_f64;\n                level.required(",
                        &slot,
                        ", || if over { Status::Succeeded } else { Status::Running });\n",
                    ])),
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
        let enter = if enters.is_empty() {
            String::from("        let _ = (state, board);\n")
        } else {
            arms("state.0", enters, "{}")
        };
        let tick = if ticks.is_empty() {
            String::from("        let _ = (state, level, board);\n")
        } else {
            arms("state.0", ticks, "{}")
        };
        (count, enter, tick)
    }
}
