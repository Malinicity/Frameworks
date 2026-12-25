//! What the process of a tool answered, admitted row by row against what it was given.

use super::{
    Proposal, Replace, SetRow, VERSION, compose, containers, moves, others, scratch, uids,
};
use crate::json::Json;
use crate::paths;
use crate::project::Scenes;
use crate::store::StoreError;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use visual::graph::Severity;

const FILE: u64 = 256 << 20;
const ROWS: usize = 512;
const TEXT: usize = 4096;

/// One row of what a tool says about the project.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReportRow {
    pub severity: Severity,
    /// The file it is about, as `res://…`, when it is about one.
    pub asset: Option<String>,
    pub message: String,
}

fn reports_of(held: &Json) -> Result<Vec<ReportRow>, StoreError> {
    let malformed = || StoreError::Refused("the answer of the tool is not well formed");
    let row = |row: &Json| {
        let [severity, asset, message] = row.list() else {
            return Err(malformed());
        };
        let severity = severity.text().and_then(Severity::of);
        let (asset, message) = (asset.text(), message.text());
        let ((severity, asset), message) =
            severity.zip(asset).zip(message).ok_or_else(malformed)?;
        if asset.len() > TEXT || message.len() > TEXT {
            return Err(StoreError::Refused(
                "the answer of the tool has a text too long",
            ));
        }
        if !asset.is_empty() {
            scratch::relative(asset)?;
        }
        Ok(ReportRow {
            severity,
            asset: (!asset.is_empty()).then(|| asset.to_owned()),
            message: message.to_owned(),
        })
    };
    list(held, "reports")?.iter().map(row).collect()
}

pub(super) fn bounded(held: &Json, key: &str) -> Result<String, StoreError> {
    let text = held.get(key).and_then(Json::text);
    let text = text.ok_or(StoreError::Refused(
        "the answer of the tool is not well formed",
    ))?;
    if text.len() > TEXT {
        return Err(StoreError::Refused(
            "the answer of the tool has a text too long",
        ));
    }
    Ok(text.to_owned())
}

pub(super) fn read(
    held: &Json,
    token: &str,
    (project, function): (&Path, &str),
    scratch: &Path,
    inputs: scratch::Inventory,
    cancel: &AtomicBool,
) -> Result<Proposal, StoreError> {
    if held.get("version").and_then(Json::whole) != Some(VERSION)
        || bounded(held, "token")? != token
    {
        return Err(StoreError::Refused("the answer is not for this question"));
    }
    let status = bounded(held, "status")?;
    if status == "refused" {
        return Err(compose::refused(held));
    }
    if status != "ok" {
        let why = bounded(held, "why")?;
        let site = held
            .get("site")
            .and_then(Json::whole)
            .map_or(-1, |held| held.max(-1));
        let said = if site >= 0 {
            [&why, " (site ", &site.to_string(), ")"].concat()
        } else {
            why
        };
        return Err(StoreError::Rejected(said));
    }
    let mut sets = sets_of(held)?;
    // The changes of nodes are shown with the properties, and account for the saved scene too.
    let nodes = list(held, "nodes")?.iter().map(set_row);
    let nodes = nodes.collect::<Result<Vec<_>, _>>()?;
    let mut inputs = inputs;
    unnamed(project, &nodes, &mut inputs, cancel)?;
    sets.extend(nodes);
    let mut files = files_of(held, &sets, (project, scratch), &inputs)?;
    let mut pairs = Vec::new();
    for row in list(held, "moves")? {
        let malformed = || StoreError::Refused("the answer of the tool is not well formed");
        let [from, to] = row.list() else {
            return Err(malformed());
        };
        let (from, to) = (from.text(), to.text());
        let (from, to) = from.zip(to).ok_or_else(malformed)?;
        pairs.push((from.to_owned(), to.to_owned()));
    }
    let known = containers::answered(held)?;
    // What the tool set, before the references of the moves are written beside it.
    let touched: Vec<String> = files.iter().map(|held| held.path.clone()).collect();
    let moves = moves::expand_known(project, &pairs, &known, &mut files, cancel)
        .map_err(StoreError::Rejected)?;
    if let Some(row) = moves.iter().find(|row| touched.contains(&row.from)) {
        return Err(StoreError::Rejected(
            ["The plan sets and moves the same file: ", &row.from].concat(),
        ));
    }
    let title = function.replace('_', " ");
    let mut letters = title.chars();
    let title = letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    });
    // What the tool was given is still what the project holds.
    inputs
        .unchanged(project, cancel)
        .map_err(StoreError::Rejected)?;
    Ok(Proposal {
        title,
        sets,
        files,
        moves,
        reports: reports_of(held)?,
        inputs,
    })
}

/// The nodes changed may not be ones that other scenes name, by where they were or are put.
fn unnamed(
    project: &Path,
    nodes: &[SetRow],
    inputs: &mut scratch::Inventory,
    cancel: &AtomicBool,
) -> Result<(), StoreError> {
    let Some(first) = nodes.first() else {
        return Ok(());
    };
    let scenes = Scenes::read(project, cancel)?;
    let claimed = nodes.iter().flat_map(compose::claimed);
    compose::unnamed_elsewhere(project, (&scenes, &first.file), claimed, inputs)
        .map_err(|why| StoreError::Rejected(why.to_string()))
}

/// A list the answer must have, however empty.
pub(super) fn list<'a>(held: &'a Json, key: &str) -> Result<&'a [Json], StoreError> {
    let Some(Json::List(rows)) = held.get(key) else {
        return Err(StoreError::Refused(
            "the answer of the tool is not well formed",
        ));
    };
    if rows.len() > ROWS {
        return Err(StoreError::Refused(
            "the tool proposes more rows than are shown",
        ));
    }
    Ok(rows)
}

pub(super) fn set_row(row: &Json) -> Result<SetRow, StoreError> {
    Ok(SetRow {
        file: bounded(row, "file")?,
        node: bounded(row, "node")?,
        property: bounded(row, "property")?,
        before: bounded(row, "before")?,
        after: bounded(row, "after")?,
    })
}

fn sets_of(held: &Json) -> Result<Vec<SetRow>, StoreError> {
    let mut sets = Vec::new();
    let mut seen = BTreeSet::new();
    for row in list(held, "sets")? {
        let row = set_row(row)?;
        if !seen.insert((row.file.clone(), row.node.clone(), row.property.clone())) {
            return Err(StoreError::Rejected(
                ["The tool sets a property twice: ", &row.property].concat(),
            ));
        }
        sets.push(row);
    }
    Ok(sets)
}

/// The saved files, each one the tool was given and each explained by the sets: a change a file
/// does not hold is refused, after what the engine added to it or left out of it was put right.
fn files_of(
    held: &Json,
    sets: &[SetRow],
    (project, scratch): (&Path, &Path),
    inputs: &scratch::Inventory,
) -> Result<Vec<Replace>, StoreError> {
    let mut named = BTreeSet::new();
    let mut files = Vec::new();
    for name in list(held, "files")? {
        let name = name.text().ok_or(StoreError::Refused(
            "the answer of the tool is not well formed",
        ))?;
        let relative = scratch::relative(name)?;
        let refused = |why: &str| StoreError::Rejected([why, ": ", &relative].concat());
        let Some(before) = inputs.editable(&relative) else {
            return Err(refused("The tool changed a file it was not given"));
        };
        if !named.insert(name) {
            return Err(refused("The tool saved a file twice"));
        }
        let mut own = sets.iter().filter(|set| set.file == name).peekable();
        if own.peek().is_none() {
            return Err(refused("The tool saved a file it set nothing in"));
        }
        let after = paths::read(&scratch.join(&relative), FILE)?.ok_or(StoreError::Refused(
            "the tool did not leave a file it said it changed",
        ))?;
        let after = proposed(project, before, after);
        if before != after {
            others::untouched(project, &relative).map_err(StoreError::Rejected)?;
            files.push(Replace {
                before: before.to_vec(),
                path: relative,
                after,
            });
        } else if own.any(|set| set.before != set.after) {
            return Err(refused("The saved file does not hold what the tool set"));
        }
    }
    if sets.iter().any(|set| !named.contains(set.file.as_str())) {
        return Err(StoreError::Refused(
            "the tool sets something in a file it did not save",
        ));
    }
    Ok(files)
}

/// The bytes a file the engine saved is proposed with, in place of `before`.
pub(super) fn proposed(project: &Path, before: &[u8], after: Vec<u8>) -> Vec<u8> {
    uids::kept(project, before, without_new_ids(before, after))
}

/// Saving a scene makes the engine number every node it did not number before, with a number it
/// draws anew each time. Numbers a scene did not have are left out of what is proposed: the
/// proposal holds what the tool changed, and is the same each time it is asked.
fn without_new_ids(before: &[u8], after: Vec<u8>) -> Vec<u8> {
    const MARK: &str = " unique_id=";
    if before
        .windows(MARK.len())
        .any(|window| window == MARK.as_bytes())
    {
        return after;
    }
    let Ok(text) = String::from_utf8(after.clone()) else {
        return after;
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(at) = rest.find(MARK) {
        out.push_str(rest.get(..at).map_or("", |held| held));
        let digits = rest.get(at + MARK.len()..).map_or("", |held| held);
        let kept = digits.trim_start_matches(|held: char| held.is_ascii_digit());
        rest = kept;
    }
    out.push_str(rest);
    out.into_bytes()
}

#[cfg(test)]
mod tests;
