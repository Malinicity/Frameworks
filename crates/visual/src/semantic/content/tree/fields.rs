//! The fields of a state as they are typed and shown, and what is picked for
//! its tasks and rules.

use super::asks;
use super::{
    CellRef, RowRef, RulePriority, TagAsk, TreeNeed, TreeRule, TreeScore, TreeState, TreeTask,
    TreeWhen, Weight,
};
use crate::graph::Float;
use crate::semantic::content::dialogue::{Slot, change, whole};
use crate::semantic::{Act, Check, STATES};

/// A part of a state that is typed or picked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeField {
    Name,
    /// The tags asked, with any nested conditions.
    Requires,
    /// The tags, separated by commas.
    Tags,
    /// The effects, by name, separated by commas.
    Effects,
    /// Whether all, any or none of the required tags are asked.
    Matching,
    /// The name of a game task or the seconds of a wait.
    Task(usize),
    /// The seconds or the event of a rule.
    Value(usize),
    /// A number of the condition of the state.
    Asks(AskPart),
    /// A number of the act of a task.
    Act(usize, ActPart),
    /// What the state needs of its variable.
    Needs,
    /// What a task writes into a variable.
    Written(usize),
    /// The chances of the state among its siblings.
    Weight,
    /// The row of the attribute it is scored by.
    Scored,
    /// What a further condition compares its variable with.
    Compared(usize),
    /// The values a game task is told with.
    Given(usize),
    /// The seconds between two looks of a task that asks again.
    Every(usize),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AskPart {
    /// Which item, quest or attribute it reads.
    Key,
    /// What it compares with.
    Value,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActPart {
    Key,
    Count,
    /// The item a trade hands over.
    Give,
    /// How many of it.
    Units,
    /// The tag of the event an aimed ability is activated with.
    Event,
}

const NOT_SECONDS: &str = "Write seconds, zero or more";
const GONE: &str = "That part of the state is gone";

fn seconds(text: &str) -> Result<Float, &'static str> {
    let number = text.trim().parse::<f64>().ok();
    let number = number.filter(|seconds| *seconds >= 0.0);
    number.and_then(Float::new).ok_or(NOT_SECONDS)
}

fn number(text: &str) -> Result<Float, &'static str> {
    let number = text.trim().parse::<f64>().ok().and_then(Float::new);
    number.ok_or("Write a number")
}

fn listed(tags: &[Box<str>]) -> String {
    let tags: Vec<&str> = tags.iter().map(|tag| &**tag).collect();
    tags.join(", ")
}

/// The names typed between commas.
fn typed_list(text: &str) -> Vec<Box<str>> {
    let names = text.split(',').map(str::trim);
    names
        .filter(|name| !name.is_empty())
        .map(Box::from)
        .collect()
}

impl TreeState {
    /// What the field of `part` shows.
    pub fn shown(&self, part: TreeField) -> String {
        match part {
            TreeField::Name => String::from(&*self.name),
            TreeField::Requires => asks::shown(&self.requires, &self.groups),
            TreeField::Effects => listed(&self.effects),
            TreeField::Tags => listed(&self.tags),
            TreeField::Matching => String::from(self.matching.word()),
            TreeField::Task(at) => match self.tasks.get(at) {
                Some(TreeTask::Wait(seconds)) => seconds.get().to_string(),
                Some(TreeTask::WaitFor(cell)) => cell.shown(),
                Some(TreeTask::Game(game)) => String::from(&*game.name),
                Some(TreeTask::Do(_) | TreeTask::Talk(_) | TreeTask::Query(..))
                | Some(TreeTask::Aim { .. } | TreeTask::Watch(_)) => String::new(),
                Some(TreeTask::Write { .. }) | None => String::new(),
            },
            TreeField::Needs => self
                .needs
                .map_or_else(String::new, |need| need.at_least.get().to_string()),
            TreeField::Written(at) => match self.tasks.get(at) {
                Some(TreeTask::Write { value, .. }) => value.get().to_string(),
                _ => String::new(),
            },
            TreeField::Compared(at) => self.compared(at),
            TreeField::Given(at) => self.given(at),
            TreeField::Every(at) => self.every_shown(at),
            TreeField::Weight => self.weight.0.to_string(),
            TreeField::Scored => match &self.score {
                TreeScore::Attribute(row) => row.to_string(),
                _ => String::new(),
            },
            TreeField::Value(at) => match self.rules.get(at).map(|rule| &rule.when) {
                Some(TreeWhen::After(seconds)) => seconds.get().to_string(),
                Some(TreeWhen::AfterCell(cell)) => cell.shown(),
                Some(TreeWhen::Event(name)) => String::from(&**name),
                _ => String::new(),
            },
            TreeField::Asks(part) => self.asked(part),
            TreeField::Act(at, part) => match self.tasks.get(at) {
                Some(TreeTask::Do(act)) => number_of(act, part),
                Some(TreeTask::Aim { ability, event, .. }) => match part {
                    ActPart::Key => ability.to_string(),
                    ActPart::Event => event.to_string(),
                    ActPart::Count | ActPart::Give | ActPart::Units => String::new(),
                },
                _ => String::new(),
            },
        }
    }

    /// A number of the condition; a quest state is said by its name.
    fn asked(&self, part: AskPart) -> String {
        let (key, value) = self.asks.pair();
        let named = usize::try_from(value).ok().and_then(|at| STATES.get(at));
        match (&self.asks, part, named) {
            (Check::Always, _, _) => String::new(),
            (_, AskPart::Key, _) => key.to_string(),
            (Check::Quest { .. }, AskPart::Value, Some(name)) => String::from(*name),
            (_, AskPart::Value, _) => value.to_string(),
        }
    }

    /// Take what was typed into the field of `part`.
    pub fn set(&mut self, part: TreeField, text: &str) -> Result<(), &'static str> {
        let text = text.trim();
        match part {
            TreeField::Name => self.name = text.into(),
            TreeField::Requires => (self.requires, self.groups) = asks::typed(text)?,
            TreeField::Effects => self.effects = typed_list(text),
            TreeField::Tags => self.tags = typed_list(text),
            TreeField::Matching => self.matching = TagAsk::of(text).ok_or(GONE)?,
            TreeField::Task(at) => match self.tasks.get_mut(at).ok_or(GONE)? {
                task @ (TreeTask::Wait(_) | TreeTask::WaitFor(_)) => {
                    *task = match CellRef::of(text) {
                        Some(cell) => TreeTask::WaitFor(cell),
                        None => TreeTask::Wait(seconds(text)?),
                    };
                }
                TreeTask::Game(held) => held.name = text.into(),
                TreeTask::Do(_)
                | TreeTask::Talk(_)
                | TreeTask::Query(..)
                | TreeTask::Watch(_)
                | TreeTask::Aim { .. }
                | TreeTask::Write { .. } => return Err(GONE),
            },
            TreeField::Needs => {
                let need = self.needs.as_mut().ok_or(GONE)?;
                need.at_least = number(text)?;
            }
            TreeField::Written(at) => match self.tasks.get_mut(at).ok_or(GONE)? {
                TreeTask::Write { value, .. } => *value = number(text)?,
                _ => return Err(GONE),
            },
            TreeField::Compared(at) => self.type_compared(at, text)?,
            TreeField::Given(at) => self.type_given(at, text)?,
            TreeField::Every(at) => self.type_every(at, text)?,
            TreeField::Weight => self.weight = Weight(whole(text)?),
            TreeField::Scored => match &mut self.score {
                TreeScore::Attribute(row) => *row = RowRef::Number(whole(text)?),
                _ => return Err(GONE),
            },
            TreeField::Asks(part) => {
                let slot = match part {
                    AskPart::Key => Slot::Key,
                    AskPart::Value => Slot::Value,
                };
                self.asks = change(&self.asks, slot, text)?;
            }
            TreeField::Act(at, part) => match self.tasks.get_mut(at) {
                Some(TreeTask::Aim { ability, event, .. }) => match part {
                    ActPart::Key => *ability = RowRef::Number(whole(text)?),
                    ActPart::Event => *event = RowRef::Number(whole(text)?),
                    ActPart::Count | ActPart::Give | ActPart::Units => return Err(GONE),
                },
                _ => {
                    let act = self.act_mut(at)?;
                    *act = numbered(act, part, whole(text)?)?;
                }
            },
            TreeField::Value(at) => match &mut self.rules.get_mut(at).ok_or(GONE)?.when {
                when @ (TreeWhen::After(_) | TreeWhen::AfterCell(_)) => {
                    *when = match CellRef::of(text) {
                        Some(cell) => TreeWhen::AfterCell(cell),
                        None => TreeWhen::After(seconds(text)?),
                    };
                }
                TreeWhen::Event(held) => *held = text.into(),
                TreeWhen::Tick | TreeWhen::Succeeded | TreeWhen::Failed | TreeWhen::Now => {
                    return Err(GONE);
                }
            },
        }
        Ok(())
    }

    /// A task of this kind after the ones it has: `game`, `wait`, `do` or
    /// `talk`.
    pub fn add_task(&mut self, kind: &str) {
        let task = match (kind, Float::new(1.0)) {
            ("wait", Some(second)) => TreeTask::Wait(second),
            ("do", _) => TreeTask::Do(Act::StartQuest(RowRef::Number(0))),
            ("talk", _) => TreeTask::Talk(None),
            ("query", _) => TreeTask::Query(None, None),
            _ => TreeTask::Game("Task".into()),
        };
        self.tasks.push(task);
    }

    fn act_mut(&mut self, at: usize) -> Result<&mut Act, &'static str> {
        match self.tasks.get_mut(at) {
            Some(TreeTask::Do(act)) => Ok(act),
            _ => Err(GONE),
        }
    }

    /// Make the act of the task at `at` another kind, keeping what still means the same.
    pub fn pick_act(&mut self, at: usize, word: &str) -> Result<(), &'static str> {
        let act = self.act_mut(at)?;
        *act = act.rekind(word).ok_or(GONE)?;
        Ok(())
    }

    /// Choose by its name the row a field names.
    pub fn pick_row(&mut self, part: TreeField, name: &str) -> Result<(), &'static str> {
        let held = match part {
            TreeField::Scored => match &mut self.score {
                TreeScore::Attribute(row) => Some(row),
                _ => None,
            },
            TreeField::Asks(AskPart::Key) => self.asks.row_mut(),
            TreeField::Act(at, part) => match (self.tasks.get_mut(at), part) {
                (Some(TreeTask::Do(act)), ActPart::Key) => act.row_mut(),
                (Some(TreeTask::Do(act)), ActPart::Give) => act.given_mut(),
                (Some(TreeTask::Aim { ability, .. }), ActPart::Key) => Some(ability),
                (Some(TreeTask::Aim { event, .. }), ActPart::Event) => Some(event),
                _ => None,
            },
            _ => None,
        };
        *held.ok_or(GONE)? = RowRef::from(name);
        Ok(())
    }

    /// Make the condition of the state another kind, keeping its numbers.
    pub fn pick_asks(&mut self, word: &str) -> Result<(), &'static str> {
        self.asks = change(&self.asks, Slot::Word, word)?;
        Ok(())
    }

    /// Ask for the variable at `variable`, or for none.
    pub fn pick_needs(&mut self, variable: Option<u16>) -> Result<(), &'static str> {
        let at_least = Float::new(1.0).ok_or(GONE)?;
        let held = self.needs.map_or(at_least, |need| need.at_least);
        self.needs = variable.map(|variable| TreeNeed {
            variable,
            at_least: held,
        });
        Ok(())
    }

    /// A task that activates an ability on the actor in the variable at
    /// `target`, after the ones it has.
    pub fn add_aim(&mut self, target: u16) {
        self.tasks.push(TreeTask::Aim {
            ability: RowRef::Number(0),
            event: RowRef::Number(0),
            target,
        });
    }

    /// Which actor variable the aim at `at` reads.
    pub fn pick_target(&mut self, at: usize, to: u16) -> Result<(), &'static str> {
        match self.tasks.get_mut(at) {
            Some(TreeTask::Aim { target, .. }) => {
                *target = to;
                Ok(())
            }
            _ => Err(GONE),
        }
    }

    /// A task that sets the variable at `variable`, after the ones it has.
    pub fn add_write(&mut self, variable: u16) -> Result<(), &'static str> {
        let value = Float::new(1.0).ok_or(GONE)?;
        self.tasks.push(TreeTask::Write {
            variable,
            add: false,
            value,
        });
        Ok(())
    }

    /// Which variable the task at `at` writes, and whether it adds to it.
    pub fn pick_write(&mut self, at: usize, to: u16, adds: bool) -> Result<(), &'static str> {
        match self.tasks.get_mut(at) {
            Some(TreeTask::Write { variable, add, .. }) => {
                (*variable, *add) = (to, adds);
                Ok(())
            }
            _ => Err(GONE),
        }
    }

    /// The place variable the query task at `at` writes into, or none.
    pub fn pick_into(&mut self, at: usize, variable: Option<u16>) -> Result<(), &'static str> {
        match self.tasks.get_mut(at) {
            Some(TreeTask::Query(_, into)) => {
                *into = variable;
                Ok(())
            }
            Some(TreeTask::Watch(watch)) => {
                watch.into = variable;
                Ok(())
            }
            _ => Err(GONE),
        }
    }

    /// A rule to the root, on an event, after the ones it has.
    pub fn add_rule(&mut self) {
        self.rules.push(TreeRule {
            id: 0,
            when: TreeWhen::Event("Event".into()),
            to: 0,
            priority: RulePriority::Normal,
            reselect: false,
        });
    }

    /// Make the rule at `at` fire on another kind of thing.
    pub fn pick_when(&mut self, at: usize, word: &str) -> Result<(), &'static str> {
        let rule = self.rules.get_mut(at).ok_or(GONE)?;
        rule.when = match word {
            "tick" => TreeWhen::Tick,
            "after" => TreeWhen::After(Float::new(1.0).ok_or(NOT_SECONDS)?),
            "event" => TreeWhen::Event("Event".into()),
            "succeeded" => TreeWhen::Succeeded,
            "failed" => TreeWhen::Failed,
            "now" => TreeWhen::Now,
            _ => return Err(GONE),
        };
        Ok(())
    }
}

fn number_of(act: &Act, part: ActPart) -> String {
    let held = match part {
        ActPart::Key => Some(act.key()),
        ActPart::Count => act.count().map(RowRef::Number),
        ActPart::Give => act.handed().map(|(give, _)| give.clone()),
        ActPart::Units => act.handed().map(|(_, units)| RowRef::Number(units)),
        ActPart::Event => None,
    };
    held.map_or_else(String::new, |held| held.to_string())
}

fn numbered(act: &Act, part: ActPart, number: u32) -> Result<Act, &'static str> {
    let handed = || {
        act.handed()
            .map(|(give, units)| (give.clone(), units))
            .ok_or(GONE)
    };
    let made = match part {
        ActPart::Key => act.with(RowRef::Number(number), act.amount()),
        ActPart::Count => act.with(act.key(), number),
        ActPart::Give => Some(act.clone().handing(RowRef::Number(number), handed()?.1)),
        ActPart::Units => Some(act.clone().handing(handed()?.0, number)),
        ActPart::Event => None,
    };
    made.ok_or(GONE)
}

impl TreeWhen {
    pub const fn word(&self) -> &'static str {
        match self {
            Self::Tick => "tick",
            Self::After(_) | Self::AfterCell(_) => "after",
            Self::Event(_) => "event",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Now => "now",
        }
    }
}

/// The kinds of thing a rule can fire on, as their words.
pub const WHENS: [&str; 6] = ["tick", "after", "event", "succeeded", "failed", "now"];
/// The priorities of a rule, as their words.
pub const PRIORITIES: [(&str, RulePriority); 3] = [
    ("critical", RulePriority::Critical),
    ("high", RulePriority::High),
    ("normal", RulePriority::Normal),
];
