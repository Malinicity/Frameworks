//! Numbers of queries and state trees read from the tables of the game, put in
//! place before anything is written. The table stays the only place that says
//! them, and a cell that is not there refuses the build.

use std::borrow::Cow;
use visual::graph::{Float, Literal, SymbolId};
use visual::semantic::{
    Amount, CellRef, Held, Query, StateTree, Symbols, TreeState, TreeTask, TreeWhen,
};

const NO_ROW: &str = "A query or a state tree reads a table row that no table of the game has.";
const TWO_ROWS: &str =
    "A query or a state tree reads a table row that two tables of the same name have.";
const NO_NUMBER: &str =
    "A query or a state tree reads a table column that is not there or holds no number.";
const UNFIT: &str = "A table cell gives a query a number it cannot run with.";
const NEGATIVE: &str = "A table cell gives a state tree a time below zero.";
const NEVER: &str = "A table cell gives a state tree no time between two looks.";

/// The number of `cell`, among the tables of `documents`.
fn number(documents: &[&Symbols], cell: &CellRef) -> Result<Float, &'static str> {
    let mut found = documents.iter().flat_map(|symbols| {
        symbols.contents.iter().filter_map(move |content| {
            let table = content.table().filter(|table| table.source.is_here())?;
            let row = table.rows.iter().find(|row| row.name == cell.row)?;
            (content.name == cell.table).then_some((*symbols, table.of, row))
        })
    });
    let (symbols, of, row) = found.next().ok_or(NO_ROW)?;
    if found.next().is_some() {
        return Err(TWO_ROWS);
    }
    let structure = symbols.structure(of).ok_or(NO_NUMBER)?;
    let field = structure
        .fields
        .iter()
        .find(|field| field.name == cell.column);
    match row.cell(field.ok_or(NO_NUMBER)?) {
        Literal::Float(value) => Ok(*value),
        Literal::Integer(value) => value
            .to_string()
            .parse()
            .ok()
            .and_then(Float::new)
            .ok_or(NO_NUMBER),
        _ => Err(NO_NUMBER),
    }
}

fn query(documents: &[&Symbols], held: &mut Query) -> Result<(), &'static str> {
    for (field, cell) in held.bound.clone() {
        let value = number(documents, &cell)?.get().to_string();
        held.set(field, &value).map_err(|_| UNFIT)?;
    }
    Ok(())
}

fn seconds(documents: &[&Symbols], cell: &CellRef) -> Result<Float, &'static str> {
    let value = number(documents, cell)?;
    (value.get() >= 0.0).then_some(value).ok_or(NEGATIVE)
}

/// Read every cell one state of a tree waits for.
fn state(documents: &[&Symbols], held: &mut TreeState) -> Result<(), &'static str> {
    for task in &mut held.tasks {
        match task {
            TreeTask::WaitFor(cell) => *task = TreeTask::Wait(seconds(documents, cell)?),
            TreeTask::WaitAbout(wait, spread) => {
                for held in [wait, spread] {
                    if let Amount::Cell(cell) = held {
                        *held = Amount::Fixed(seconds(documents, cell)?);
                    }
                }
            }
            TreeTask::Game(game) => {
                for value in &mut game.values {
                    read(documents, value)?;
                }
            }
            TreeTask::Watch(watch) => {
                if let Amount::Cell(cell) = &watch.every {
                    let every = number(documents, cell)?;
                    if every.get() <= 0.0 {
                        return Err(NEVER);
                    }
                    watch.every = Amount::Fixed(every);
                }
            }
            _ => {}
        }
    }
    for rule in &mut held.rules {
        if let TreeWhen::AfterCell(cell) = &rule.when {
            rule.when = TreeWhen::After(seconds(documents, cell)?);
        }
    }
    for compare in &mut held.compares {
        read(documents, &mut compare.value)?;
    }
    Ok(())
}

/// What is wrong, and at which state of the tree, the root being state zero.
fn tree(documents: &[&Symbols], held: &mut StateTree) -> Result<(), (&'static str, u32)> {
    let mut states = (0..).zip(&mut held.states);
    states.try_for_each(|(at, held)| state(documents, held).map_err(|why| (why, at)))
}

/// Put the number of its cell where one is waited for.
fn read(documents: &[&Symbols], value: &mut Amount) -> Result<(), &'static str> {
    if let Amount::Cell(cell) = value {
        *value = Amount::Fixed(number(documents, cell)?);
    }
    Ok(())
}

/// Whether anything of `what` still waits for a cell.
pub(crate) fn waits(what: &Held) -> bool {
    match what {
        Held::Query(query) => !query.bound.is_empty(),
        Held::StateTree(tree) => tree.states.iter().any(|state| {
            let cell = |held: &Amount| matches!(held, Amount::Cell(_));
            state.tasks.iter().any(|task| match task {
                TreeTask::WaitFor(_) => true,
                TreeTask::WaitAbout(wait, spread) => cell(wait) || cell(spread),
                TreeTask::Game(game) => game.values.iter().any(cell),
                TreeTask::Watch(watch) => cell(&watch.every),
                _ => false,
            }) || state
                .rules
                .iter()
                .any(|rule| matches!(rule.when, TreeWhen::AfterCell(_)))
                || state.compares.iter().any(|held| cell(&held.value))
        }),
        _ => false,
    }
}

/// `symbols` with every cell of its queries and trees read from `documents`, or
/// the content that could not be, why, and the state of it when it is a tree.
pub(crate) fn baked<'a>(
    mut symbols: Cow<'a, Symbols>,
    documents: &[&Symbols],
) -> Result<Cow<'a, Symbols>, (SymbolId, &'static str, Option<u32>)> {
    if !symbols.contents.iter().any(|held| waits(&held.what)) {
        return Ok(symbols);
    }
    for content in &mut symbols.to_mut().contents {
        let done = match &mut content.what {
            Held::Query(held) => query(documents, held).map_err(|why| (why, None)),
            Held::StateTree(held) => tree(documents, held).map_err(|(why, at)| (why, Some(at))),
            _ => Ok(()),
        };
        done.map_err(|(why, at)| (content.id, why, at))?;
    }
    Ok(symbols)
}
