//! Changes to a tree that keep every state where its parent says, and the
//! fields of a state as they are typed and shown.

use super::{MAX_STATES, RulePriority, StateTree, TreeRule, TreeState, TreeTask, TreeWhen};
use crate::graph::Float;
use crate::semantic::content::dialogue::{Slot, change, whole};
use crate::semantic::{Act, Check, STATES};

/// A part of a state that is typed or picked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeField {
    Name,
    Requires,
    /// The tags, separated by commas.
    Tags,
    /// The name of a game task or the seconds of a wait.
    Task(usize),
    /// The seconds or the event of a rule.
    Value(usize),
    /// A number of the condition of the state.
    Asks(AskPart),
    /// A number of the act of a task.
    Act(usize, ActPart),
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
}

const NOT_SECONDS: &str = "Write seconds, zero or more";
const GONE: &str = "That part of the state is gone";

fn seconds(text: &str) -> Result<Float, &'static str> {
    let number = text.trim().parse::<f64>().ok();
    let number = number.filter(|seconds| *seconds >= 0.0);
    number.and_then(Float::new).ok_or(NOT_SECONDS)
}

/// A name no state has yet, from `base`.
fn free_name(states: &[TreeState], base: &str) -> Box<str> {
    let taken = |name: &str| states.iter().any(|state| *state.name == *name);
    let mut name = String::from(base);
    let mut at = 2u32;
    while taken(&name) {
        name = [base, " ", &at.to_string()].concat();
        at += 1;
    }
    name.into()
}

impl StateTree {
    /// A new state under `at`, after the ones it has. Returns where it is.
    pub fn add_child(&mut self, at: usize) -> Option<usize> {
        if self.states.len() >= MAX_STATES {
            return None;
        }
        let parent = u16::try_from(at).ok().filter(|_| at < self.states.len())?;
        let place = self.end(at);
        let state = TreeState {
            name: free_name(&self.states, "State"),
            parent: Some(parent),
            ..TreeState::default()
        };
        let mut order: Vec<usize> = (0..self.states.len()).collect();
        order.insert(place, self.states.len());
        self.states.push(state);
        self.arrange(&order);
        Some(place)
    }

    /// Take the state at `at` and what is under it away, with the rules that
    /// led there. The root stays.
    pub fn remove(&mut self, at: usize) -> bool {
        if at == 0 || at >= self.states.len() {
            return false;
        }
        let gone = at..self.end(at);
        let order: Vec<usize> = (0..self.states.len())
            .filter(|old| !gone.contains(old))
            .collect();
        self.arrange(&order);
        true
    }

    /// Move the state at `at` before the sibling above it, or after the one
    /// below. Returns where it is now; nothing when there is no sibling there.
    pub fn shift(&mut self, at: usize, up: bool) -> Option<usize> {
        let parent = self.states.get(at)?.parent;
        let sibling = |next: &usize| {
            self.states
                .get(*next)
                .is_some_and(|state| state.parent == parent)
        };
        let end = self.end(at);
        let (first, second) = if up {
            let above = (0..at).rev().find(sibling)?;
            (above..at, at..end)
        } else {
            let below = Some(end).filter(sibling)?;
            (at..end, below..self.end(below))
        };
        let place = if up {
            first.start
        } else {
            first.start + second.len()
        };
        let mut order: Vec<usize> = (0..first.start).collect();
        order.extend(second.clone());
        order.extend(first);
        order.extend(order.len()..self.states.len());
        self.arrange(&order);
        Some(place)
    }

    /// Put the states in `order`, given by where each one is now, and point
    /// parents and rules at where they end up. A rule to a state left out goes.
    fn arrange(&mut self, order: &[usize]) {
        let mut moved = vec![None; self.states.len()];
        for (new, old) in order.iter().enumerate() {
            if let Some(slot) = moved.get_mut(*old) {
                *slot = u16::try_from(new).ok();
            }
        }
        let new = |old: u16| moved.get(usize::from(old)).copied().flatten();
        let mut held: Vec<Option<TreeState>> = self.states.drain(..).map(Some).collect();
        for old in order {
            let Some(mut state) = held.get_mut(*old).and_then(Option::take) else {
                continue;
            };
            state.parent = state.parent.and_then(new);
            state.rules.retain_mut(|rule| {
                let to = new(rule.to);
                if let Some(to) = to {
                    rule.to = to;
                }
                to.is_some()
            });
            self.states.push(state);
        }
    }
}

impl TreeState {
    /// What the field of `part` shows.
    pub fn shown(&self, part: TreeField) -> String {
        match part {
            TreeField::Name => String::from(&*self.name),
            TreeField::Requires => String::from(&*self.requires),
            TreeField::Tags => {
                let tags: Vec<&str> = self.tags.iter().map(|tag| &**tag).collect();
                tags.join(", ")
            }
            TreeField::Task(at) => match self.tasks.get(at) {
                Some(TreeTask::Wait(seconds)) => seconds.get().to_string(),
                Some(TreeTask::Game(name)) => String::from(&**name),
                Some(TreeTask::Do(_) | TreeTask::Talk(_)) | None => String::new(),
            },
            TreeField::Value(at) => match self.rules.get(at).map(|rule| &rule.when) {
                Some(TreeWhen::After(seconds)) => seconds.get().to_string(),
                Some(TreeWhen::Event(name)) => String::from(&**name),
                _ => String::new(),
            },
            TreeField::Asks(part) => self.asked(part),
            TreeField::Act(at, part) => match self.tasks.get(at) {
                Some(TreeTask::Do(act)) => number_of(*act, part),
                _ => String::new(),
            },
        }
    }

    /// A number of the condition; a quest state is said by its name.
    fn asked(&self, part: AskPart) -> String {
        let (key, value) = self.asks.pair();
        let named = usize::try_from(value).ok().and_then(|at| STATES.get(at));
        match (self.asks, part, named) {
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
            TreeField::Requires => self.requires = text.into(),
            TreeField::Tags => {
                let tags = text.split(',').map(str::trim);
                self.tags = tags.filter(|tag| !tag.is_empty()).map(Box::from).collect();
            }
            TreeField::Task(at) => match self.tasks.get_mut(at).ok_or(GONE)? {
                TreeTask::Wait(held) => *held = seconds(text)?,
                TreeTask::Game(held) => *held = text.into(),
                TreeTask::Do(_) | TreeTask::Talk(_) => return Err(GONE),
            },
            TreeField::Asks(part) => {
                let slot = match part {
                    AskPart::Key => Slot::Key,
                    AskPart::Value => Slot::Value,
                };
                self.asks = change(self.asks, slot, text)?;
            }
            TreeField::Act(at, part) => {
                let act = self.act_mut(at)?;
                *act = numbered(*act, part, whole(text)?)?;
            }
            TreeField::Value(at) => match &mut self.rules.get_mut(at).ok_or(GONE)?.when {
                TreeWhen::After(held) => *held = seconds(text)?,
                TreeWhen::Event(held) => *held = text.into(),
                TreeWhen::Tick | TreeWhen::Succeeded | TreeWhen::Failed => return Err(GONE),
            },
        }
        Ok(())
    }

    /// A task of this kind after the ones it has: `game`, `wait`, `do` or
    /// `talk`.
    pub fn add_task(&mut self, kind: &str) {
        let task = match (kind, Float::new(1.0)) {
            ("wait", Some(second)) => TreeTask::Wait(second),
            ("do", _) => TreeTask::Do(Act::StartQuest(0)),
            ("talk", _) => TreeTask::Talk(None),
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

    /// Make the act of the task at `at` another kind, keeping its numbers.
    pub fn pick_act(&mut self, at: usize, word: &str) -> Result<(), &'static str> {
        let act = self.act_mut(at)?;
        *act = Act::make(word, act.key(), act.amount()).ok_or(GONE)?;
        Ok(())
    }

    /// Make the condition of the state another kind, keeping its numbers.
    pub fn pick_asks(&mut self, word: &str) -> Result<(), &'static str> {
        self.asks = change(self.asks, Slot::Word, word)?;
        Ok(())
    }

    /// A rule to the root, on an event, after the ones it has.
    pub fn add_rule(&mut self) {
        self.rules.push(TreeRule {
            when: TreeWhen::Event("Event".into()),
            to: 0,
            priority: RulePriority::Normal,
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
            _ => return Err(GONE),
        };
        Ok(())
    }
}

fn number_of(act: Act, part: ActPart) -> String {
    let held = match part {
        ActPart::Key => Some(act.key()),
        ActPart::Count => act.count(),
        ActPart::Give => act.handed().map(|(give, _)| give),
        ActPart::Units => act.handed().map(|(_, units)| units),
    };
    held.map_or_else(String::new, |number| number.to_string())
}

fn numbered(act: Act, part: ActPart, number: u32) -> Result<Act, &'static str> {
    Ok(match part {
        ActPart::Key => act.with(number, act.amount()),
        ActPart::Count => act.with(act.key(), number),
        ActPart::Give => act.handing(number, act.handed().ok_or(GONE)?.1),
        ActPart::Units => act.handing(act.handed().ok_or(GONE)?.0, number),
    })
}

impl TreeWhen {
    pub const fn word(&self) -> &'static str {
        match self {
            Self::Tick => "tick",
            Self::After(_) => "after",
            Self::Event(_) => "event",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
        }
    }
}

/// The kinds of thing a rule can fire on, as their words.
pub const WHENS: [&str; 5] = ["tick", "after", "event", "succeeded", "failed"];
/// The priorities of a rule, as their words.
pub const PRIORITIES: [(&str, RulePriority); 3] = [
    ("critical", RulePriority::Critical),
    ("high", RulePriority::High),
    ("normal", RulePriority::Normal),
];
