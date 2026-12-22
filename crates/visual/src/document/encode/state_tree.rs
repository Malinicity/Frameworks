//! The record of a state tree: one line per state, then one per thing it
//! holds.

use super::Writer;
use crate::semantic::{Check, RulePriority, StateTree, TreeTask, TreeWhen};

impl Writer {
    pub(super) fn state_tree(&mut self, held: &StateTree) {
        self.line();
        for state in &held.states {
            self.word("state ").text(&state.name);
            match state.parent {
                Some(parent) => self.word(" under=").number(parent),
                None => self.word(" root"),
            };
            self.line();
            if !state.requires.is_empty() {
                self.word("requires ").text(&state.requires).line();
            }
            if state.asks != Check::Always {
                self.word("asks ").check(state.asks).line();
            }
            for tag in &state.tags {
                self.word("tag ").text(tag).line();
            }
            for task in &state.tasks {
                match task {
                    TreeTask::Wait(seconds) => self.word("wait ").number(seconds.get()),
                    TreeTask::Game(name) => self.word("game ").text(name),
                    TreeTask::Do(act) => self.word("do ").act(*act),
                    TreeTask::Talk(Some(id)) => self.word("talk ").number(id.number()),
                    TreeTask::Talk(None) => self.word("talk none"),
                };
                self.line();
            }
            for rule in &state.rules {
                self.word("rule ").word(rule.when.word());
                match &rule.when {
                    TreeWhen::After(seconds) => {
                        self.word(" ").number(seconds.get());
                    }
                    TreeWhen::Event(name) => {
                        self.word(" ").text(name);
                    }
                    TreeWhen::Tick | TreeWhen::Succeeded | TreeWhen::Failed => {}
                }
                self.word(" to=").number(rule.to).word(match rule.priority {
                    RulePriority::Critical => " critical",
                    RulePriority::High => " high",
                    RulePriority::Normal => " normal",
                });
                self.line();
            }
        }
        self.word("end statetree").line();
    }
}
