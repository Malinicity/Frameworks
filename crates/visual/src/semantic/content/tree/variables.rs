//! Local values of a tree: what a run starts from, what a state needs of one,
//! and the changes that keep every reference to one where it points.

use super::{REMOVED, RowRef, StateTree, TagAsk, TreeLink, TreeScore, TreeTask, is_word};
use crate::graph::Float;

pub const MAX_TREE_VARIABLES: usize = 32;
/// The kinds of variable, as their words.
pub const VARIABLE_KINDS: [&str; 9] = [
    "flag",
    "whole",
    "number",
    "place",
    "attribute",
    "ratio",
    "items",
    "ready",
    "actor",
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TreeVariable {
    /// Which variable this is.
    pub id: u32,
    pub name: Box<str>,
    /// What every run starts from.
    pub start: TreeValue,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TreeValue {
    Flag(bool),
    Whole(i64),
    Number(Float),
    /// A place in the world, which a query writes; a run starts at the origin.
    Place,
    /// An actor the game names; a run starts with none.
    Actor,
    /// Read from the game whenever it is asked, never written: the attribute
    /// of this row of the actor.
    Attribute(RowRef),
    /// One attribute of the actor over another.
    Ratio(RowRef, RowRef),
    /// How many of the item of this row the actor holds.
    Items(RowRef),
    /// Whether the actor could activate the ability of this row now.
    Ready(RowRef),
}

/// A state is chosen only while a variable holds at least this much; a flag
/// holds one while it is set.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TreeNeed {
    pub variable: u16,
    pub at_least: Float,
}

impl TreeValue {
    pub const fn word(&self) -> &'static str {
        match self {
            Self::Flag(_) => "flag",
            Self::Whole(_) => "whole",
            Self::Number(_) => "number",
            Self::Place => "place",
            Self::Actor => "actor",
            Self::Attribute(_) => "attribute",
            Self::Ratio(..) => "ratio",
            Self::Items(_) => "items",
            Self::Ready(_) => "ready",
        }
    }

    /// The table whose rows the numbers of a value of the game name.
    pub const fn rows(&self) -> Option<(&'static str, u32)> {
        match self {
            Self::Attribute(_) | Self::Ratio(..) => Some(("Attribute", 1)),
            Self::Items(_) => Some(("Item", 0)),
            Self::Ready(_) => Some(("Ability", 0)),
            _ => None,
        }
    }

    /// Whether it is a number a state can be chosen by.
    pub const fn is_number(&self) -> bool {
        !matches!(self, Self::Place | Self::Actor)
    }

    /// Whether the game is asked for it: nothing writes it and no run keeps it.
    pub const fn is_read(&self) -> bool {
        matches!(
            self,
            Self::Attribute(_) | Self::Ratio(..) | Self::Items(_) | Self::Ready(_)
        )
    }

    /// The attribute a ratio divides by, as typed.
    pub fn over_shown(&self) -> Option<String> {
        match self {
            Self::Ratio(_, over) => Some(over.to_string()),
            _ => None,
        }
    }

    /// This ratio over the attribute of the row `text` says.
    pub fn typed_over(&self, text: &str) -> Result<Self, &'static str> {
        const NOT_ROW: &str = "Write a row number";
        match self {
            Self::Ratio(of, _) => {
                let over = text.trim().parse().map_err(|_| NOT_ROW)?;
                Ok(Self::Ratio(of.clone(), RowRef::Number(over)))
            }
            _ => Err("Only a ratio divides"),
        }
    }

    /// The starting value as typed; a place has none.
    pub fn shown(&self) -> String {
        match self {
            Self::Flag(value) => u8::from(*value).to_string(),
            Self::Whole(value) => value.to_string(),
            Self::Number(value) => value.get().to_string(),
            Self::Place | Self::Actor => String::new(),
            Self::Attribute(row) | Self::Ratio(row, _) | Self::Items(row) | Self::Ready(row) => {
                row.to_string()
            }
        }
    }

    /// The value `text` says, of the same kind.
    pub fn typed(&self, text: &str) -> Result<Self, &'static str> {
        const NOT_FLAG: &str = "Write 0 or 1";
        const NOT_WHOLE: &str = "Write a whole number";
        const NOT_NUMBER: &str = "Write a number";
        const NOT_ROW: &str = "Write a row number";
        let text = text.trim();
        let row = || {
            let number = text.parse().map(RowRef::Number);
            number.map_err(|_| NOT_ROW)
        };
        match self {
            Self::Flag(_) => match text {
                "0" => Ok(Self::Flag(false)),
                "1" => Ok(Self::Flag(true)),
                _ => Err(NOT_FLAG),
            },
            Self::Whole(_) => text.parse().map(Self::Whole).map_err(|_| NOT_WHOLE),
            Self::Number(_) => {
                let number = text.parse::<f64>().ok().and_then(Float::new);
                number.map(Self::Number).ok_or(NOT_NUMBER)
            }
            Self::Place => Err("A place starts at the origin"),
            Self::Actor => Err("The game names an actor; a run starts with none"),
            Self::Attribute(_) => row().map(Self::Attribute),
            Self::Ratio(_, over) => Ok(Self::Ratio(row()?, over.clone())),
            Self::Items(_) => row().map(Self::Items),
            Self::Ready(_) => row().map(Self::Ready),
        }
    }

    /// The first value of the kind `word` names.
    pub fn of(word: &str) -> Option<Self> {
        Some(match word {
            "flag" => Self::Flag(false),
            "whole" => Self::Whole(0),
            "number" => Self::Number(Float::new(0.0)?),
            "place" => Self::Place,
            "actor" => Self::Actor,
            // Attributes count from one, items from none.
            "attribute" => Self::Attribute(RowRef::Number(1)),
            "ratio" => Self::Ratio(RowRef::Number(1), RowRef::Number(1)),
            "items" => Self::Items(RowRef::Number(0)),
            "ready" => Self::Ready(RowRef::Number(0)),
            _ => return None,
        })
    }
}

/// A part of a variable that is typed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VariablePart {
    Name,
    Start,
    /// What a ratio divides by.
    Over,
}

/// Where `old` points once the variable at `gone` is taken out. What was that
/// one, or was broken already, says it was removed.
pub(super) fn closed_up(old: u16, gone: usize) -> u16 {
    match usize::from(old).cmp(&gone) {
        _ if old == REMOVED => REMOVED,
        std::cmp::Ordering::Less => old,
        std::cmp::Ordering::Equal => REMOVED,
        std::cmp::Ordering::Greater => old.saturating_sub(1),
    }
}

impl StateTree {
    /// Take what was typed about the variable at `at`.
    pub fn set_variable(
        &mut self,
        at: usize,
        part: VariablePart,
        text: &str,
    ) -> Result<(), &'static str> {
        const GONE: &str = "That variable is gone";
        let held = self.variables.get_mut(at).ok_or(GONE)?;
        match part {
            VariablePart::Name => held.name = text.trim().into(),
            VariablePart::Start => held.start = held.start.typed(text)?,
            VariablePart::Over => held.start = held.start.typed_over(text)?,
        }
        Ok(())
    }

    /// Choose by its name the row the variable at `at` reads.
    pub fn pick_source(
        &mut self,
        at: usize,
        part: VariablePart,
        name: &str,
    ) -> Result<(), &'static str> {
        const GONE: &str = "That variable is gone";
        let held = self.variables.get_mut(at).ok_or(GONE)?;
        let row = match (&mut held.start, part) {
            (
                TreeValue::Attribute(row)
                | TreeValue::Items(row)
                | TreeValue::Ready(row)
                | TreeValue::Ratio(row, _),
                VariablePart::Start,
            )
            | (TreeValue::Ratio(_, row), VariablePart::Over) => row,
            _ => return Err("That variable names no row"),
        };
        *row = RowRef::from(name);
        Ok(())
    }

    /// Make the variable at `at` another kind, starting from its first value.
    /// What could only work with the old kind lets go of it.
    pub fn pick_kind(&mut self, at: usize, word: &str) -> Result<(), &'static str> {
        const GONE: &str = "That variable is gone";
        let start = TreeValue::of(word).ok_or(GONE)?;
        let held = self.variables.get_mut(at).ok_or(GONE)?;
        if held.start.word() == word {
            return Ok(());
        }
        let place = start == TreeValue::Place;
        let actor = start == TreeValue::Actor;
        let numeric = start.is_number();
        let written = numeric && !start.is_read();
        held.start = start;
        let Ok(at_u16) = u16::try_from(at) else {
            return Err(GONE);
        };
        for state in &mut self.states {
            if !numeric && state.score == TreeScore::Variable(at_u16) {
                state.score = TreeScore::None;
            }
            if place {
                state.needs = state.needs.filter(|need| usize::from(need.variable) != at);
                state
                    .compares
                    .retain(|held| usize::from(held.variable) != at);
            }
            if !written {
                state.keep_tasks(|task| {
                    !matches!(task, TreeTask::Write { variable, .. } if usize::from(*variable) == at)
                });
            }
            if !actor {
                state.keep_tasks(|task| {
                    !matches!(task, TreeTask::Aim { target, .. } if usize::from(*target) == at)
                });
            }
            for task in &mut state.tasks {
                if let TreeTask::Query(_, into) = task
                    && !place
                    && into.is_some_and(|into| usize::from(into) == at)
                {
                    *into = None;
                }
            }
        }
        Ok(())
    }

    /// A variable of this kind after the ones there are, with a name none has.
    pub fn add_variable(&mut self, word: &str) -> Option<usize> {
        let start = TreeValue::of(word)?;
        if self.variables.len() >= MAX_TREE_VARIABLES {
            return None;
        }
        let taken = |name: &str| self.variables.iter().any(|held| *held.name == *name);
        let mut name = String::from("value");
        let mut at = 2u32;
        while taken(&name) {
            name = ["value ", &at.to_string()].concat();
            at += 1;
        }
        self.variables.push(TreeVariable {
            id: 0,
            name: name.into(),
            start,
        });
        Some(self.variables.len() - 1)
    }

    /// Take a variable away. What read or wrote it stays and says it is gone,
    /// for the one who made it to choose again.
    pub fn remove_variable(&mut self, gone: usize) -> bool {
        if gone >= self.variables.len() {
            return false;
        }
        self.variables.remove(gone);
        for state in &mut self.states {
            if let Some(link) = &mut state.runs {
                link.close_up(gone);
            }
            if let TreeScore::Variable(variable) = &mut state.score {
                *variable = closed_up(*variable, gone);
            }
            if let Some(need) = &mut state.needs {
                need.variable = closed_up(need.variable, gone);
            }
            for held in &mut state.compares {
                held.variable = closed_up(held.variable, gone);
            }
            for task in &mut state.tasks {
                match task {
                    TreeTask::Aim { target, .. } => *target = closed_up(*target, gone),
                    TreeTask::Write { variable, .. } => *variable = closed_up(*variable, gone),
                    TreeTask::Query(_, Some(into)) => *into = closed_up(*into, gone),
                    TreeTask::Wait(_)
                    | TreeTask::WaitFor(_)
                    | TreeTask::Game(_)
                    | TreeTask::Do(_)
                    | TreeTask::Talk(_)
                    | TreeTask::Query(_, None) => {}
                }
            }
        }
        true
    }

    /// The names are words no other variable has, and every reference is to a
    /// variable of a kind it can read or write.
    pub(super) fn admit_variables(&self) -> bool {
        let mut names = std::collections::BTreeSet::new();
        let named = self.variables.len() <= MAX_TREE_VARIABLES
            && self
                .variables
                .iter()
                .all(|held| is_word(&held.name) && names.insert(&held.name));
        let kind = |at: u16| self.variables.get(usize::from(at)).map(|held| &held.start);
        let rows = self.variables.iter().all(|held| match &held.start {
            TreeValue::Attribute(row) | TreeValue::Items(row) | TreeValue::Ready(row) => {
                row.admitted()
            }
            TreeValue::Ratio(of, over) => of.admitted() && over.admitted(),
            _ => true,
        });
        // What was removed is a draft the compiler refuses, not a wrong tree.
        let fits =
            |at: u16, takes: fn(&TreeValue) -> bool| at == REMOVED || kind(at).is_some_and(takes);
        let number = |at: u16| fits(at, TreeValue::is_number);
        let needed = |at: u16| fits(at, |value| *value != TreeValue::Place);
        let written = |at: u16| fits(at, |value| value.is_number() && !value.is_read());
        named
            && rows
            && self.states.iter().all(|state| {
                let ours = |link: &TreeLink| link.uses.iter().all(|held| fits(held.of, |_| true));
                state.runs.as_ref().is_none_or(ours)
                    && state.needs.is_none_or(|need| needed(need.variable))
                    && state.compares.iter().all(|held| needed(held.variable))
                    && match state.score {
                        TreeScore::Variable(variable) => number(variable),
                        TreeScore::None | TreeScore::Attribute(_) => true,
                    }
                    && state.tasks.iter().all(|task| match task {
                        TreeTask::Write { variable, .. } => written(*variable),
                        TreeTask::Aim { target, .. } => {
                            fits(*target, |value| *value == TreeValue::Actor)
                        }
                        TreeTask::Query(_, Some(into)) => {
                            fits(*into, |value| *value == TreeValue::Place)
                        }
                        _ => true,
                    })
            })
    }
}

impl StateTree {
    /// Whether it says what a tree of the first form could not.
    pub(crate) fn widened(&self) -> bool {
        let mut variables = self.variables.iter();
        let mut tasks = self.states.iter().flat_map(|state| &state.tasks);
        variables.any(|held| matches!(held.start, TreeValue::Ready(_) | TreeValue::Actor))
            || self.renumbered()
            || self.broken()
            || tasks.any(|task| matches!(task, TreeTask::Aim { .. }))
            || self.states.iter().any(|state| {
                let asked = state.requires.len() > 1 || state.matching != TagAsk::All;
                asked || !state.groups.is_empty() || !state.effects.is_empty()
            })
    }
}
