//! The record of a state tree.

use super::super::{FormatError, Problem};
use super::dialogue::{self, act, check};
use super::lines::{Line, Lines};
use super::symbols::identity;
use super::{admit, reserve};
use crate::graph::Float;
use crate::semantic::{
    Check, Content, Held, MAX_STATE_RULES, MAX_STATE_TAGS, MAX_STATE_TASKS, MAX_STATES, PRIORITIES,
    StateTree, Symbols, TreeRule, TreeState, TreeTask, TreeWhen,
};

pub(super) fn state_tree(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
) -> Result<(), FormatError> {
    let id = identity(&mut head)?;
    let name = head.text()?.into_boxed_str();
    head.finish()?;
    let mut held = StateTree::default();
    loop {
        let mut line = lines.required()?;
        let word = line.word()?;
        if word == "end" {
            line.keyword("statetree")?;
            line.finish()?;
            reserve(&mut symbols.contents, line.number())?;
            let what = Held::StateTree(held);
            symbols.contents.push(Content { id, name, what });
            return Ok(());
        }
        if word == "state" {
            admit(&line, held.states.len(), MAX_STATES)?;
            let state = state(&mut line)?;
            reserve(&mut held.states, line.number())?;
            held.states.push(state);
        } else {
            let misplaced = line.fail(Problem::Malformed);
            let state = held.states.last_mut().ok_or(misplaced)?;
            part(word, &mut line, state)?;
        }
        line.finish()?;
    }
}

fn state(line: &mut Line<'_>) -> Result<TreeState, FormatError> {
    let name = line.text()?.into_boxed_str();
    let place = line.word()?;
    let parent = if place == "root" {
        None
    } else {
        let number = place.strip_prefix("under=");
        let number = number.and_then(|number| number.parse().ok());
        Some(number.ok_or(line.fail(Problem::Malformed))?)
    };
    Ok(TreeState {
        name,
        parent,
        ..TreeState::default()
    })
}

fn seconds(line: &mut Line<'_>) -> Result<Float, FormatError> {
    let held = line.parse()?;
    Float::new(held).ok_or(line.fail(Problem::Malformed))
}

/// One line of what the last state holds.
fn part(word: &str, line: &mut Line<'_>, state: &mut TreeState) -> Result<(), FormatError> {
    match word {
        "requires" if state.requires.is_empty() => state.requires = line.text()?.into(),
        "asks" if state.asks == Check::Always => state.asks = check(line)?,
        "tag" => {
            admit(line, state.tags.len(), MAX_STATE_TAGS)?;
            reserve(&mut state.tags, line.number())?;
            state.tags.push(line.text()?.into());
        }
        "wait" | "game" | "do" | "talk" => {
            admit(line, state.tasks.len(), MAX_STATE_TASKS)?;
            reserve(&mut state.tasks, line.number())?;
            let task = match word {
                "wait" => TreeTask::Wait(seconds(line)?),
                "do" => TreeTask::Do(act(line)?),
                "talk" => TreeTask::Talk(dialogue::target(line)?),
                _ => TreeTask::Game(line.text()?.into()),
            };
            state.tasks.push(task);
        }
        "rule" => {
            admit(line, state.rules.len(), MAX_STATE_RULES)?;
            reserve(&mut state.rules, line.number())?;
            let when = match line.word()? {
                "tick" => TreeWhen::Tick,
                "after" => TreeWhen::After(seconds(line)?),
                "event" => TreeWhen::Event(line.text()?.into()),
                "succeeded" => TreeWhen::Succeeded,
                "failed" => TreeWhen::Failed,
                _ => return Err(line.fail(Problem::Malformed)),
            };
            let to = line.assignment("to=")?;
            let word = line.word()?;
            let mut priorities = PRIORITIES.iter();
            let found = priorities.find(|(held, _)| *held == word);
            let (_, priority) = found.ok_or(line.fail(Problem::Malformed))?;
            let priority = *priority;
            state.rules.push(TreeRule { when, to, priority });
        }
        _ => return Err(line.fail(Problem::Malformed)),
    }
    Ok(())
}
