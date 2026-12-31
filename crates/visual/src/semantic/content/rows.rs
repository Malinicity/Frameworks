//! The rows a beat or a state names. A dialogue and a state tree hold a row by its name
//! only; numbers exist only in what the compiler writes, given by the rows of the project.

use super::{Act, Beat, Check, Held, TreeScore, TreeTask, TreeValue, is_row_name};
use crate::semantic::Symbols;
use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::fmt;

/// A table whose rows a beat or a state names.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RowKind {
    Tag,
    Ability,
    Item,
    Quest,
    Attribute,
    Event,
    Effect,
}

impl RowKind {
    pub const ALL: [Self; 7] = [
        Self::Tag,
        Self::Ability,
        Self::Item,
        Self::Quest,
        Self::Attribute,
        Self::Event,
        Self::Effect,
    ];

    /// The name of the structure of its table.
    pub const fn table(self) -> &'static str {
        match self {
            Self::Tag => "Tag",
            Self::Ability => "Ability",
            Self::Item => "Item",
            Self::Quest => "Quest",
            Self::Attribute => "Attribute",
            Self::Event => "Event",
            Self::Effect => "Effect",
        }
    }

    pub fn of(table: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.table() == table)
    }

    /// The number of the first row.
    pub const fn first(self) -> u32 {
        match self {
            Self::Attribute => 1,
            Self::Event => Act::FIRST_EVENT,
            Self::Tag | Self::Ability | Self::Item | Self::Quest | Self::Effect => 0,
        }
    }
}

/// What a beat or a state names a row by.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RowRef {
    /// The row of this name, wherever it stands in its table.
    Named(Box<str>),
    /// A number that is no row of a table of the project: an event of the game's own, a
    /// row the game brings itself, or a slot of a number of a conversation.
    Number(u32),
}

impl RowRef {
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Named(name) => Some(name),
            Self::Number(_) => None,
        }
    }

    pub const fn number(&self) -> Option<u32> {
        match self {
            Self::Named(_) => None,
            Self::Number(number) => Some(*number),
        }
    }

    /// Whether it is a number, or a name a row can have.
    pub(super) fn admitted(&self) -> bool {
        self.name().is_none_or(is_row_name)
    }
}

/// The name, or the digits of the number.
impl fmt::Display for RowRef {
    fn fmt(&self, shown: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Named(name) => shown.write_str(name),
            Self::Number(number) => number.fmt(shown),
        }
    }
}

impl From<u32> for RowRef {
    fn from(number: u32) -> Self {
        Self::Number(number)
    }
}

impl From<&str> for RowRef {
    fn from(name: &str) -> Self {
        Self::Named(name.into())
    }
}

/// The table a condition or an act reads, with the number of its first row.
type Reads = Option<(&'static str, u32)>;

/// The row a part keeps when what it is about changes: the same where the table is the
/// same, the first of the new one for a name of another table, and a number as it is.
pub(crate) fn carried(row: RowRef, from: Reads, to: Reads) -> RowRef {
    match row {
        RowRef::Named(_) if from.map(|held| held.0) != to.map(|held| held.0) => {
            RowRef::Number(to.map_or(0, |held| held.1))
        }
        row => row,
    }
}

/// The rows of the tables of a project, by name, in their order.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RowIndex {
    tables: BTreeMap<RowKind, Vec<Box<str>>>,
}

impl RowIndex {
    /// The tables these documents declare. The first table of a kind is the one that
    /// counts, and one with rows before one with none.
    pub fn of<'a>(documents: impl IntoIterator<Item = &'a Symbols>) -> Self {
        let mut index = Self::default();
        for symbols in documents {
            let tables = symbols.contents.iter().filter_map(|held| held.table());
            for table in tables.filter(|table| table.source.is_here()) {
                let structure = symbols.structure(table.of);
                let Some(kind) = structure.and_then(|held| RowKind::of(&held.name)) else {
                    continue;
                };
                let held = index.tables.entry(kind).or_default();
                if held.is_empty() {
                    *held = table.rows.iter().map(|row| row.name.clone()).collect();
                }
            }
        }
        index
    }

    /// Whether some document declares the table.
    pub fn holds(&self, kind: RowKind) -> bool {
        self.tables.contains_key(&kind)
    }

    pub fn name(&self, kind: RowKind, number: u32) -> Option<&str> {
        let at = usize::try_from(number.checked_sub(kind.first())?).ok()?;
        Some(self.tables.get(&kind)?.get(at)?)
    }

    pub fn number(&self, kind: RowKind, name: &str) -> Option<u32> {
        let rows = self.tables.get(&kind)?;
        let at = rows.iter().position(|row| **row == *name)?;
        kind.first().checked_add(u32::try_from(at).ok()?)
    }

    /// Every row of the table with its number.
    pub fn rows(&self, kind: RowKind) -> impl Iterator<Item = (u32, &str)> {
        let rows = self.tables.get(&kind).into_iter().flatten();
        (kind.first()..).zip(rows.map(|name| &**name))
    }
}

/// Where in a dialogue or a state tree a row is named.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RowPlace {
    Beat(usize),
    State(usize),
    /// A variable of a tree.
    Variable,
}

/// Why a row cannot be given its number.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RowWrong {
    /// A name of a row of a table no document declares.
    NoTable,
    /// A name no row of the table has.
    NoRow,
    /// A number given where the table is: the row is to be named.
    ByNumber,
}

/// A row that cannot be given its number, and where it is named.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RowFault {
    pub place: RowPlace,
    pub kind: RowKind,
    pub wrong: RowWrong,
}

type Visit<'a, E> = dyn FnMut(RowPlace, RowKind, &mut RowRef) -> Result<(), E> + 'a;

/// One row of the table `reads` names. A number below the first row is no row: the events
/// there are the game's own.
fn row<E>(
    place: RowPlace,
    reads: Reads,
    held: &mut RowRef,
    visit: &mut Visit<'_, E>,
) -> Result<(), E> {
    let Some(kind) = reads.and_then(|(table, _)| RowKind::of(table)) else {
        return Ok(());
    };
    if held.number().is_some_and(|number| number < kind.first()) {
        return Ok(());
    }
    visit(place, kind, held)
}

fn act<E>(place: RowPlace, act: &mut Act, visit: &mut Visit<'_, E>) -> Result<(), E> {
    let reads = act.reads();
    if let Some(held) = act.row_mut() {
        row(place, reads, held, visit)?;
    }
    if let Some(give) = act.given_mut() {
        row(place, Some(("Item", 0)), give, visit)?;
    }
    Ok(())
}

fn check<E>(place: RowPlace, check: &mut Check, visit: &mut Visit<'_, E>) -> Result<(), E> {
    let reads = check.reads();
    match check.row_mut() {
        Some(held) => row(place, reads, held, visit),
        None => Ok(()),
    }
}

impl Held {
    /// Every row a dialogue or a state tree names, which `visit` may change. Anything
    /// else names none.
    pub fn each_row<E>(&mut self, visit: &mut Visit<'_, E>) -> Result<(), E> {
        match self {
            Self::Dialogue(dialogue) => {
                for (at, beat) in dialogue.beats.iter_mut().enumerate() {
                    let place = RowPlace::Beat(at);
                    match beat {
                        Beat::Do { act: held, .. } => act(place, held, visit)?,
                        Beat::Branch { checks, .. } => {
                            for held in checks {
                                check(place, held, visit)?;
                            }
                        }
                        Beat::Offer { options } => {
                            for offer in options {
                                for held in offer.shown.iter_mut().chain(&mut offer.usable) {
                                    check(place, held, visit)?;
                                }
                            }
                        }
                        // The key of an event waited for is the game's, not a row.
                        Beat::Say { .. }
                        | Beat::Ask { .. }
                        | Beat::Wait { .. }
                        | Beat::Event { .. }
                        | Beat::Call { .. }
                        | Beat::Random { .. } => {}
                    }
                }
            }
            Self::StateTree(tree) => {
                let attribute = Some(("Attribute", 1));
                for (at, state) in tree.states.iter_mut().enumerate() {
                    let place = RowPlace::State(at);
                    check(place, &mut state.asks, visit)?;
                    if let TreeScore::Attribute(held) = &mut state.score {
                        row(place, attribute, held, visit)?;
                    }
                    for task in &mut state.tasks {
                        match task {
                            TreeTask::Do(held) => act(place, held, visit)?,
                            TreeTask::Aim { ability, event, .. } => {
                                row(place, Some(("Ability", 0)), ability, visit)?;
                                row(place, Some(("Tag", 0)), event, visit)?;
                            }
                            TreeTask::Wait(_)
                            | TreeTask::WaitFor(_)
                            | TreeTask::WaitAbout(..)
                            | TreeTask::Game(_)
                            | TreeTask::Talk(_)
                            | TreeTask::Query(..)
                            | TreeTask::Watch(_)
                            | TreeTask::Write { .. } => {}
                        }
                    }
                }
                for held in &mut tree.variables {
                    let (place, reads) = (RowPlace::Variable, held.start.rows());
                    match &mut held.start {
                        TreeValue::Attribute(one)
                        | TreeValue::Items(one)
                        | TreeValue::Ready(one) => row(place, reads, one, visit)?,
                        TreeValue::Ratio(of, over) => {
                            row(place, reads, of, visit)?;
                            row(place, reads, over, visit)?;
                        }
                        TreeValue::Flag(_)
                        | TreeValue::Whole(_)
                        | TreeValue::Number(_)
                        | TreeValue::Place
                        | TreeValue::Actor
                        | TreeValue::Distance(_) => {}
                    }
                }
            }
            Self::Table(_)
            | Self::Timeline(_)
            | Self::Query(_)
            | Self::Widget(_)
            | Self::Animation(_) => {}
        }
        Ok(())
    }

    /// The same when nothing can be refused.
    pub(crate) fn visit_rows(&mut self, mut visit: impl FnMut(RowKind, &mut RowRef)) {
        let done: Result<(), Infallible> = self.each_row(&mut |_, kind, held| {
            visit(kind, held);
            Ok(())
        });
        match done {
            Ok(()) => {}
            Err(never) => match never {},
        }
    }

    /// Every row it names, with the table the row is of.
    pub fn rows_named(&self) -> Vec<(RowKind, RowRef)> {
        let mut found = Vec::new();
        if matches!(self, Self::Dialogue(_) | Self::StateTree(_)) {
            let mut held = self.clone();
            held.visit_rows(|kind, row| found.push((kind, row.clone())));
        }
        found
    }

    /// The numbers it gives rows by.
    fn numbers(&self) -> BTreeSet<(RowKind, u32)> {
        let named = self.rows_named().into_iter();
        let numbers = named.filter_map(|(kind, row)| Some((kind, row.number()?)));
        numbers.collect()
    }

    /// Whether it gives by number a row that `before` does not.
    pub fn numbers_anew(&self, before: &Self) -> bool {
        !self.numbers().is_subset(&before.numbers())
    }

    /// Name the row of every number that `index` has a row for, but those `before` gave
    /// as they are. A number is how a document of an earlier form named a row, and what a
    /// new part starts with.
    pub fn name_rows(&mut self, index: &RowIndex, before: Option<&Self>) {
        let kept = before.map_or_else(BTreeSet::new, Self::numbers);
        self.visit_rows(|kind, held| {
            let Some(number) = held.number() else {
                return;
            };
            if let Some(name) = index.name(kind, number)
                && !kept.contains(&(kind, number))
            {
                *held = RowRef::Named(name.into());
            }
        });
    }

    /// Give every name the number its row has in `index`, for what the compiler writes.
    pub fn number_rows(&mut self, index: &RowIndex) -> Result<(), RowFault> {
        self.each_row(&mut |place, kind, held| {
            let fault = |wrong| RowFault { place, kind, wrong };
            match held {
                RowRef::Named(name) => {
                    let missing = if index.holds(kind) {
                        RowWrong::NoRow
                    } else {
                        RowWrong::NoTable
                    };
                    let number = index.number(kind, name).ok_or(fault(missing))?;
                    *held = RowRef::Number(number);
                    Ok(())
                }
                RowRef::Number(number) => match index.name(kind, *number) {
                    Some(_) => Err(fault(RowWrong::ByNumber)),
                    None => Ok(()),
                },
            }
        })
    }
}

impl Symbols {
    /// Name every row given by number by the tables of these declarations: what a
    /// document of an earlier form holds, which only its own tables could mean.
    pub(crate) fn name_own_rows(&mut self) {
        let index = RowIndex::of([&*self]);
        for content in &mut self.contents {
            content.what.name_rows(&index, None);
        }
    }
}
