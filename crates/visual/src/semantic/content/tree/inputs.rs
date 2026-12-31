//! What a state takes as numbers or table cells: what a game task is told with,
//! and the further conditions on its variables, as they are typed and shown.

use super::{Amount, Compare, MAX_STATE_COMPARES, REMOVED, TreeCompare, TreeState, TreeTask};
use crate::graph::Float;
use crate::semantic::content::CellRef;

/// Values one game task is told with.
pub const MAX_TASK_VALUES: usize = 4;

const NOT_AMOUNT: &str = "Write a number or a table cell, as @Table.Row.column";
const NOT_COMPARED: &str =
    "Write a number, a table cell as @Table.Row.column, or variable and its place";
const VARIABLE: &str = "variable ";
const TOO_MANY_VALUES: &str = "A task takes at most 4 values";
const TOO_MANY_CONDITIONS: &str = "A state holds at most 8 further conditions";
const GONE: &str = "That part of the state is gone";

/// A task the game does, by its name, and what it is told with it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GameTask {
    pub name: Box<str>,
    pub values: Vec<Amount>,
}

impl From<&str> for GameTask {
    fn from(name: &str) -> Self {
        Self {
            name: name.into(),
            values: Vec::new(),
        }
    }
}

impl Amount {
    /// The number, the cell or the variable `text` says, or none.
    #[must_use]
    pub fn of(text: &str) -> Option<Self> {
        let text = text.trim();
        if let Some(at) = text.strip_prefix(VARIABLE) {
            let at = at.trim().parse().ok().filter(|at| *at != REMOVED);
            return at.map(Self::Variable);
        }
        if let Some(cell) = CellRef::of(text) {
            return Some(Self::Cell(cell));
        }
        let number = text.parse().ok().and_then(Float::new);
        number.map(Self::Fixed)
    }

    #[must_use]
    pub fn shown(&self) -> String {
        match self {
            Self::Fixed(value) => value.get().to_string(),
            Self::Cell(cell) => cell.shown(),
            Self::Variable(REMOVED) => String::from("variable gone"),
            Self::Variable(at) => [VARIABLE, &at.to_string()].concat(),
        }
    }
}

impl TreeState {
    /// One condition more, on the variable at `variable`, after the ones it has.
    pub fn add_compare(&mut self, variable: u16) -> Result<(), &'static str> {
        if self.compares.len() >= MAX_STATE_COMPARES {
            return Err(TOO_MANY_CONDITIONS);
        }
        let value = Amount::Fixed(Float::new(1.0).ok_or(NOT_AMOUNT)?);
        self.compares.push(TreeCompare {
            or: false,
            variable,
            op: Compare::AtLeast,
            value,
        });
        Ok(())
    }

    pub fn remove_compare(&mut self, at: usize) -> Result<(), &'static str> {
        if at >= self.compares.len() {
            return Err(GONE);
        }
        self.compares.remove(at);
        Ok(())
    }

    /// The further condition at `at`, to choose how it joins and compares.
    pub fn compare_mut(&mut self, at: usize) -> Result<&mut TreeCompare, &'static str> {
        self.compares.get_mut(at).ok_or(GONE)
    }

    pub(super) fn compared(&self, at: usize) -> String {
        let held = self.compares.get(at);
        held.map_or_else(String::new, |held| held.value.shown())
    }

    pub(super) fn type_compared(&mut self, at: usize, text: &str) -> Result<(), &'static str> {
        let value = Amount::of(text).ok_or(NOT_COMPARED)?;
        self.compare_mut(at)?.value = value;
        Ok(())
    }

    /// The values of the game task at `at`, separated by commas.
    pub(super) fn given(&self, at: usize) -> String {
        match self.tasks.get(at) {
            Some(TreeTask::Game(game)) => {
                let values: Vec<String> = game.values.iter().map(Amount::shown).collect();
                values.join(", ")
            }
            _ => String::new(),
        }
    }

    pub(super) fn type_given(&mut self, at: usize, text: &str) -> Result<(), &'static str> {
        let Some(TreeTask::Game(game)) = self.tasks.get_mut(at) else {
            return Err(GONE);
        };
        let text = text.trim();
        let mut values = Vec::new();
        if !text.is_empty() {
            for part in text.split(',') {
                if values.len() >= MAX_TASK_VALUES {
                    return Err(TOO_MANY_VALUES);
                }
                let value = Amount::of(part)
                    .filter(|value| !matches!(value, Amount::Variable(_)))
                    .ok_or(NOT_AMOUNT)?;
                values.push(value);
            }
        }
        game.values = values;
        Ok(())
    }
}
