//! The record of a state tree: one line per state, then one per thing it
//! holds.

use super::Writer;
use crate::graph::SymbolId;
use crate::semantic::{
    Amount, Check, REMOVED, RulePriority, StateTree, TagAsk, TreePick, TreeScore, TreeTask,
    TreeValue, TreeWhen, WatchPart, Weight,
};

impl Writer {
    pub(super) fn state_tree(&mut self, held: &StateTree) {
        self.line();
        for variable in &held.variables {
            self.word("variable ").text(&variable.name).word(" ");
            self.word(variable.start.word());
            match &variable.start {
                TreeValue::Attribute(row) | TreeValue::Items(row) | TreeValue::Ready(row) => {
                    self.word(" ").row(row);
                }
                TreeValue::Ratio(of, over) => {
                    self.word(" ").row(of).word(" ").row(over);
                }
                TreeValue::Flag(_) | TreeValue::Whole(_) | TreeValue::Number(_) => {
                    self.word(" ").word(&variable.start.shown());
                }
                TreeValue::Distance(to) => {
                    self.word(" ").place(*to);
                }
                TreeValue::Place | TreeValue::Actor => {}
            }
            self.line();
        }
        for state in &held.states {
            self.word("state ").text(&state.name);
            match state.parent {
                Some(parent) => self.word(" under=").number(parent),
                None => self.word(" root"),
            };
            self.line();
            for tag in &state.requires {
                self.word("requires ").text(tag).line();
            }
            for group in &state.groups {
                self.word("group ").text(&group.written()).line();
            }
            if state.matching != TagAsk::All {
                self.word("match ").word(state.matching.word()).line();
            }
            if state.asks != Check::Always {
                self.word("asks ").check(&state.asks).line();
            }
            if let Some(need) = state.needs {
                self.word("needs ").place(need.variable).word(" ");
                self.number(need.at_least.get()).line();
            }
            for held in &state.compares {
                self.word(if held.or { "needs or " } else { "needs " });
                self.place(held.variable).word(" ").word(held.op.word());
                self.word(" ").amount(&held.value).line();
            }
            match state.pick {
                TreePick::Ordered => {}
                TreePick::Highest => {
                    self.word("pick highest").line();
                }
                TreePick::Weighted => {
                    self.word("pick weighted").line();
                }
            }
            if state.weight != Weight::default() {
                self.word("weight ").number(state.weight.0).line();
            }
            match &state.score {
                TreeScore::None => {}
                TreeScore::Variable(variable) => {
                    self.word("score variable ").place(*variable).line();
                }
                TreeScore::Attribute(row) => {
                    self.word("score attribute ").row(row).line();
                }
            }
            if state.breakpoint {
                self.word("breakpoint");
                if let Some(held) = &state.trigger {
                    // A state reads variables of its tree and nothing else,
                    // and a variable is always written.
                    self.trigger(held);
                }
                self.line();
            }
            if let Some(link) = &state.runs {
                self.word("runs ").number(link.tree.number()).line();
                for held in &link.uses {
                    self.word("uses ").place(held.of).word(" ");
                    self.text(&held.variable).line();
                }
            }
            for tag in &state.tags {
                self.word("tag ").text(tag).line();
            }
            for effect in &state.effects {
                self.word("effect ").text(effect).line();
            }
            for task in &state.tasks {
                match task {
                    TreeTask::Wait(seconds) => self.word("wait ").number(seconds.get()),
                    TreeTask::WaitFor(cell) => self.word("wait ").word(&cell.shown()),
                    TreeTask::WaitAbout(seconds, deviation) => self
                        .word("wait ")
                        .amount(seconds)
                        .word(" ")
                        .amount(deviation),
                    TreeTask::Game(game) => {
                        self.word("game ").text(&game.name);
                        for value in &game.values {
                            self.word(" ").amount(value);
                        }
                        &mut *self
                    }
                    TreeTask::Do(act) => self.word("do ").act(act),
                    TreeTask::Talk(Some(id)) => self.word("talk ").number(id.number()),
                    TreeTask::Talk(None) => self.word("talk none"),
                    TreeTask::Query(query, into) => self.query_task(*query, *into),
                    TreeTask::Watch(watch) => {
                        self.query_task(watch.query, watch.into);
                        self.word(" every ").amount(&watch.every);
                        let parts = [WatchPart::Seen, WatchPart::Distance, WatchPart::Unseen];
                        for (word, part) in ["seen", "distance", "unseen"].into_iter().zip(parts) {
                            if let Some(at) = watch.held(part) {
                                self.word(" ").word(word).word(" ").place(at);
                            }
                        }
                        &mut *self
                    }
                    TreeTask::Aim {
                        ability,
                        event,
                        target,
                    } => {
                        self.word("aim ").row(ability).word(" ").row(event);
                        self.word(" ").place(*target)
                    }
                    TreeTask::Write {
                        variable,
                        add,
                        value,
                    } => {
                        self.word("write ").place(*variable);
                        self.word(if *add { " add " } else { " set " });
                        self.number(value.get())
                    }
                };
                self.line();
            }
            for slot in (0..state.tasks.len()).filter(|slot| state.is_optional(*slot)) {
                self.word("optional ").number(slot).line();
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
                    TreeWhen::AfterCell(cell) => {
                        self.word(" ").word(&cell.shown());
                    }
                    TreeWhen::Tick | TreeWhen::Succeeded | TreeWhen::Failed | TreeWhen::Now => {}
                }
                self.word(" to=").place(rule.to).word(match rule.priority {
                    RulePriority::Critical => " critical",
                    RulePriority::High => " high",
                    RulePriority::Normal => " normal",
                });
                if rule.reselect {
                    self.word(" reselect");
                }
                self.line();
            }
        }
        if held.renumbered() {
            self.word("ids ").number(held.issued);
            for identity in held.identities() {
                self.word(" ").number(identity);
            }
            self.line();
        }
        self.word("end statetree").line();
    }

    /// A number written in place, the cell it is read from, or the variable
    /// that holds it.
    fn amount(&mut self, value: &Amount) -> &mut Self {
        match value {
            Amount::Fixed(value) => self.number(value.get()),
            Amount::Cell(cell) => self.word(&cell.shown()),
            Amount::Variable(at) => self.word("variable ").place(*at),
        }
    }

    fn query_task(&mut self, query: Option<SymbolId>, into: Option<u16>) -> &mut Self {
        match query {
            Some(id) => self.word("query ").number(id.number()),
            None => self.word("query none"),
        };
        if let Some(into) = into {
            self.word(" into ").place(into);
        }
        self
    }

    /// The place of a state or of a variable, or that it was removed.
    fn place(&mut self, at: u16) -> &mut Self {
        match at {
            REMOVED => self.word("gone"),
            _ => self.number(at),
        }
    }
}
