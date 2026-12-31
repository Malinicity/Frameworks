//! How the text of a field is read and written.

use super::super::{Amount, CellRef, TreeTask};
use crate::graph::Float;

pub(super) const NOT_SECONDS: &str = "Write seconds, zero or more";

pub(super) fn seconds(text: &str) -> Result<Float, &'static str> {
    let number = text.trim().parse::<f64>().ok();
    let number = number.filter(|seconds| *seconds >= 0.0);
    number.and_then(Float::new).ok_or(NOT_SECONDS)
}

/// The text of one number or cell of a wait.
pub(super) fn said(held: &Amount) -> String {
    match held {
        Amount::Fixed(value) => value.get().to_string(),
        Amount::Cell(cell) => cell.shown(),
        Amount::Variable(_) => String::new(),
    }
}

/// The wait typed as its seconds, or as its seconds and their deviation.
pub(super) fn waited(text: &str) -> Result<TreeTask, &'static str> {
    let amount = |word: &str| match CellRef::of(word) {
        Some(cell) => Ok(Amount::Cell(cell)),
        None => seconds(word).map(Amount::Fixed),
    };
    if let Some((wait, spread)) = text.trim().split_once(' ') {
        return Ok(TreeTask::WaitAbout(amount(wait)?, amount(spread.trim())?));
    }
    Ok(match CellRef::of(text) {
        Some(cell) => TreeTask::WaitFor(cell),
        None => TreeTask::Wait(seconds(text)?),
    })
}

pub(super) fn number(text: &str) -> Result<Float, &'static str> {
    let number = text.trim().parse::<f64>().ok().and_then(Float::new);
    number.ok_or("Write a number")
}

pub(super) fn listed(tags: &[Box<str>]) -> String {
    let tags: Vec<&str> = tags.iter().map(|tag| &**tag).collect();
    tags.join(", ")
}

/// The names typed between commas.
pub(super) fn typed_list(text: &str) -> Vec<Box<str>> {
    let names = text.split(',').map(str::trim);
    names
        .filter(|name| !name.is_empty())
        .map(Box::from)
        .collect()
}
