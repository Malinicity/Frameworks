//! What is asked of the list of breakpoints, and what one is to do while it is
//! written, before it is applied as one step.

use crate::studio::build::Target;
use crate::studio::run::points::readable_variables;
use crate::studio::{Message, Studio};
use iced::Task;
use std::fmt;
use visual::graph::{
    Compare, Condition, Constant, DataType, Hits, MAX_LOGGED, Message as Logged, Trigger,
    ValueType, Watched, can_be_read,
};

#[derive(Clone, Debug)]
pub enum Msg {
    Show(Target),
    /// To the breakpoint after, or before.
    Step(bool),
    Switch(Target, bool),
    Remove(Target),
    All(bool),
    RemoveAll,
    /// Write what the breakpoint of this node does.
    Open(Target),
    /// What the condition reads; none is no condition.
    Value(Option<Watched>),
    Compare(Compare),
    Against(String),
    Hits(HitRule),
    Count(String),
    Logs(bool),
    Text(String),
    /// Write a value with the message, or no longer.
    Shows(Watched),
    Apply,
    Close,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HitRule {
    Always,
    Exactly,
    From,
    Every,
}

impl HitRule {
    pub(in crate::studio) const ALL: [Self; 4] =
        [Self::Always, Self::Exactly, Self::From, Self::Every];

    pub(in crate::studio) const fn label(self) -> &'static str {
        match self {
            Self::Always => "Every hit",
            Self::Exactly => "Only hit",
            Self::From => "From hit",
            Self::Every => "Every Nth",
        }
    }
}

/// A value a breakpoint can read, as the pickers name it.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub(in crate::studio) watched: Option<Watched>,
    pub(in crate::studio) name: String,
}

impl fmt::Display for Choice {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.name)
    }
}

pub struct Form {
    pub(in crate::studio) target: Target,
    pub(in crate::studio) value: Option<Watched>,
    pub(in crate::studio) compare: Compare,
    pub(in crate::studio) against: String,
    pub(in crate::studio) hits: HitRule,
    pub(in crate::studio) count: String,
    pub(in crate::studio) logs: bool,
    pub(in crate::studio) text: String,
    pub(in crate::studio) shown: Vec<Watched>,
    pub(in crate::studio) problem: Option<&'static str>,
}

impl Form {
    fn of(target: Target, trigger: &Trigger) -> Self {
        let condition = trigger.condition;
        let (hits, count) = match trigger.hits {
            None => (HitRule::Always, String::new()),
            Some(held) => {
                let rule = match held {
                    Hits::Exactly(_) => HitRule::Exactly,
                    Hits::From(_) => HitRule::From,
                    Hits::Every(_) => HitRule::Every,
                };
                (rule, held.number().to_string())
            }
        };
        let log = trigger.log.as_ref();
        Self {
            target,
            value: condition.map(|held| held.value),
            compare: condition.map_or(Compare::Equal, |held| held.compare),
            against: condition.map_or_else(String::new, |held| held.against.written()),
            hits,
            count,
            logs: log.is_some(),
            text: log.map_or_else(String::new, |held| held.text.to_string()),
            shown: log.map_or_else(Vec::new, |held| held.values.clone()),
            problem: None,
        }
    }

    fn write(&mut self, message: Msg) {
        self.problem = None;
        match message {
            Msg::Value(value) => self.value = value,
            Msg::Compare(compare) => self.compare = compare,
            Msg::Against(against) => self.against = against,
            Msg::Hits(hits) => self.hits = hits,
            Msg::Count(count) => self.count = count,
            Msg::Logs(logs) => self.logs = logs,
            Msg::Text(text) => self.text = text,
            Msg::Shows(value) => {
                if let Some(at) = self.shown.iter().position(|held| *held == value) {
                    self.shown.remove(at);
                } else if self.shown.len() < MAX_LOGGED {
                    self.shown.push(value);
                } else {
                    self.problem = Some("A message writes at most eight values");
                }
            }
            _ => {}
        }
    }

    /// What is written, as a breakpoint does it; `ty` is the type of what the
    /// condition reads.
    fn trigger(&self, off: bool, ty: Option<DataType>) -> Result<Trigger, &'static str> {
        let condition = match self.value {
            None => None,
            Some(value) => {
                let ty = ty.ok_or("What the condition reads is gone")?;
                let against = Constant::parse(ty, self.against.trim()).ok_or(match ty {
                    DataType::Integer => "Compare it with a whole number",
                    DataType::Float => "Compare it with a decimal number",
                    DataType::Boolean => "Compare it with true or false",
                    _ => "A condition cannot read this type",
                })?;
                let condition = Condition {
                    value,
                    compare: self.compare,
                    against,
                };
                if !condition.admits() {
                    return Err("True and false are only equal or different");
                }
                Some(condition)
            }
        };
        let how = match self.hits {
            HitRule::Always => None,
            HitRule::Exactly => Some(Hits::Exactly as fn(u32) -> Hits),
            HitRule::From => Some(Hits::From as fn(u32) -> Hits),
            HitRule::Every => Some(Hits::Every as fn(u32) -> Hits),
        };
        let hits = match how {
            None => None,
            Some(how) => {
                let count = self.count.trim().parse::<u32>().ok();
                let count = count.filter(|count| *count > 0);
                Some(how(count.ok_or("Write how many hits, one or more")?))
            }
        };
        let log = self.logs.then(|| Logged {
            text: self.text.as_str().into(),
            values: self.shown.clone(),
        });
        if log
            .as_ref()
            .is_some_and(|held| held.text.trim().is_empty() && held.values.is_empty())
        {
            return Err("Write a message, or choose a value to write");
        }
        Ok(Trigger {
            off,
            condition,
            hits,
            log,
        })
    }
}

impl Studio {
    pub(super) fn points_message(&mut self, message: Msg) -> Task<Message> {
        match message {
            Msg::Show(target) => return self.go_to_point(target),
            Msg::Step(forward) => return self.step_point(forward),
            Msg::Switch(target, on) => self.switch_point(target, on),
            Msg::Remove(target) => {
                self.run.form = self.run.form.take().filter(|held| held.target != target);
                self.remove_point(target);
            }
            Msg::All(on) => self.switch_every_point(on),
            Msg::RemoveAll => {
                self.run.form = None;
                self.remove_every_point();
            }
            Msg::Open(target) => self.open_point(target),
            Msg::Apply => self.apply_point(),
            Msg::Close => self.run.form = None,
            written => {
                if let Some(form) = self.run.form.as_mut() {
                    form.write(written);
                }
            }
        }
        Task::none()
    }

    fn open_point(&mut self, target: Target) {
        let held = self.trigger_at(target);
        self.run.form = held.map(|held| Form::of(target, &held));
    }

    fn apply_point(&mut self) {
        let Some(form) = &self.run.form else {
            return;
        };
        let target = form.target;
        let Some(held) = self.trigger_at(target) else {
            self.run.form = None;
            self.status = "The breakpoint is gone";
            return;
        };
        let value = form.value;
        let ty = value.and_then(|value| self.watched_type(target, value));
        let written = form.trigger(held.off, ty);
        let outcome = written.and_then(|trigger| self.set_trigger(target, trigger));
        match outcome {
            Ok(()) => {
                self.run.form = None;
                self.status = "Breakpoint changed";
            }
            Err(why) => {
                if let Some(form) = self.run.form.as_mut() {
                    form.problem = Some(why);
                }
            }
        }
    }

    /// What a breakpoint at `target` can read: the whole numbers, decimals and
    /// booleans its graph gives and its function holds, or those of its tree.
    pub(in crate::studio) fn choices(&self, target: Target) -> Vec<Choice> {
        if let Some((tree, _)) = self.state_at(target) {
            let variables = readable_variables(tree);
            let choices = variables.map(|(id, name)| Choice {
                watched: Some(Watched::Variable(id)),
                name: ["Variable · ", name].concat(),
            });
            return choices.collect();
        }
        let Target::Node {
            document, graph, ..
        } = target
        else {
            return Vec::new();
        };
        let mut documents = self.workspace.documents().iter();
        let Some(held) = documents.find(|held| held.id().number() == document) else {
            return Vec::new();
        };
        let authoring = held.authoring();
        let mut choices = Vec::new();
        for variable in authoring.locals_of(graph) {
            if can_be_read(variable.ty()) {
                choices.push(Choice {
                    watched: Some(Watched::Variable(variable.id)),
                    name: ["Local · ", &variable.name].concat(),
                });
            }
        }
        let session = authoring.session(graph);
        for node in session.into_iter().flat_map(|held| held.graph().nodes()) {
            for spec in node.outputs() {
                let ValueType::Data(ty) = spec.ty else {
                    continue;
                };
                if !can_be_read(ty) {
                    continue;
                }
                let label = match spec.label() {
                    "" => "Value",
                    label => label,
                };
                let number = node.id().number();
                let shown = (number + 1).to_string();
                choices.push(Choice {
                    watched: Some(Watched::Output {
                        node: number,
                        pin: spec.pin,
                    }),
                    name: [node.title(), " · ", label, " (n", &shown, ")"].concat(),
                });
            }
        }
        choices
    }
}

#[cfg(test)]
mod tests;
