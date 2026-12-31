//! Which column of the tables of a game names which rows, class or function, and how
//! the ports of a calculation name a row. This is the one statement of it: a rename
//! walks it, the compiler walks it to refuse what names nothing, and the editor offers
//! the choices of a cell by it.

mod table;

pub use table::RELATIONS;

use super::{Held, Structure, Symbols};
use crate::graph::Literal;
use std::collections::BTreeSet;

/// What a function the rules name is to the effect that names it.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum CalculationRole {
    Magnitude,
    Execution,
}

/// The functions the tables name, each with what it is for.
pub type Calculations = BTreeSet<(CalculationRole, Box<str>)>;

/// The input of a calculation that reads an attribute of the source, before its name.
pub const SOURCE_PORT: &str = "Source_";
/// The same of the target.
pub const TARGET_PORT: &str = "Target_";
/// The input that reads the number the caller brings under a tag, before [`caller_form`].
pub const CALLER_PORT: &str = "Caller_";
/// The input that reads the attribute of the source a table cell names, before
/// the cell as `CellRef::port_form` writes it.
pub const SOURCE_CELL_PORT: &str = "SourceCell_";
/// The same of the target.
pub const TARGET_CELL_PORT: &str = "TargetCell_";

/// The input of an execution that is 1 when the source has a tag and 0 when not,
/// before [`caller_form`].
pub const SOURCE_TAG_PORT: &str = "SourceTag_";
/// The same of the target.
pub const TARGET_TAG_PORT: &str = "TargetTag_";
/// The input of an execution given a number from 0 to 1 drawn for it. `Roll_`
/// and a word name another draw of the same run.
pub const ROLL_PORT: &str = "Roll";
/// The output of an execution that applies an effect when it is not 0, before
/// the name of the effect in [`caller_form`].
pub const APPLY_PORT: &str = "Apply_";

/// A tag as the name of an input writes it, which has no dots.
pub fn caller_form(tag: &str) -> String {
    tag.replace('.', "_")
}

/// What a cell names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    /// A row of the table of the structure of this name.
    Row(&'static str),
    /// An ability graph class.
    Class,
    /// A pure function of a document.
    Function(CalculationRole),
    Dialogue,
}

/// Which of the three names of a `@Table.Row.column` cell, with the table it is in.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CellPart<T> {
    Table,
    Row(T),
    Column(T),
}

impl CellPart<Box<str>> {
    pub fn borrowed(&self) -> CellPart<&str> {
        match self {
            Self::Table => CellPart::Table,
            Self::Row(table) => CellPart::Row(table),
            Self::Column(table) => CellPart::Column(table),
        }
    }
}

impl Copy for CellPart<&str> {}

impl<'a> Subject<'a> {
    /// The structure of the table whose row got another name.
    pub fn rows_of(self) -> Option<&'a str> {
        match self {
            Self::Row(of) | Self::TableRow { of, .. } => Some(of),
            Self::Cell(_) | Self::Class | Self::Function | Self::Dialogue => None,
        }
    }

    /// What the cells of queries and trees say of it.
    pub fn cell(self) -> Option<CellPart<&'a str>> {
        match self {
            Self::TableRow { table, .. } => Some(CellPart::Row(table)),
            Self::Cell(part) => Some(part),
            Self::Row(_) | Self::Class | Self::Function | Self::Dialogue => None,
        }
    }
}

/// What got another name, as a cell can name it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Subject<'a> {
    /// A row of the table of the structure of this name.
    Row(&'a str),
    /// The same from the panel of the table itself, whose cells follow too.
    TableRow {
        of: &'a str,
        table: &'a str,
    },
    /// What a `@Table.Row.column` cell says of a table.
    Cell(CellPart<&'a str>),
    Class,
    Function,
    Dialogue,
}

impl Target {
    pub fn is(self, subject: Subject<'_>) -> bool {
        match (self, subject) {
            (Self::Row(table), Subject::Row(of) | Subject::TableRow { of, .. }) => table == of,
            (Self::Class, Subject::Class)
            | (Self::Function(_), Subject::Function)
            | (Self::Dialogue, Subject::Dialogue) => true,
            _ => false,
        }
    }
}

/// One thing a column names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Link {
    pub to: Target,
    /// What a build says of a name that names nothing.
    pub lacks: &'static str,
    /// Whether the table may be absent because code declares its rows.
    pub by_hand: bool,
    /// Whether an empty cell is refused too.
    pub needed: bool,
}

impl Link {
    const fn by_hand(mut self) -> Self {
        self.by_hand = true;
        self
    }

    const fn needed(mut self) -> Self {
        self.needed = true;
        self
    }
}

/// The value of another cell of the row that says what a cell names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Choice {
    Whole(i64),
    Word(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub enum Names {
    One(Link),
    /// Names separated by commas.
    Several(Link),
    /// One, of what the cell of this field chooses.
    Chosen(&'static str, &'static [(Choice, Link)]),
}

#[derive(Clone, Copy, Debug)]
pub struct Relation {
    /// The structure of the table.
    pub of: &'static str,
    pub field: &'static str,
    pub names: Names,
}

/// What the column `field` of the table of the structure `of` names.
pub fn relation(of: &str, field: &str) -> Option<&'static Relation> {
    let mut all = RELATIONS.iter();
    all.find(|held| held.of == of && held.field == field)
}

impl Relation {
    /// What it names where another cell says `word`.
    pub fn worded(&self, word: &str) -> Option<Link> {
        let Names::Chosen(_, choices) = self.names else {
            return None;
        };
        let found = choices
            .iter()
            .find(|(held, _)| matches!(held, Choice::Word(held) if *held == word));
        found.map(|(_, link)| *link)
    }

    /// What its cell names in `row`; none where another cell chooses nothing.
    pub fn link(&self, structure: &Structure, row: &Literal) -> Option<Link> {
        match self.names {
            Names::One(link) | Names::Several(link) => Some(link),
            Names::Chosen(by, choices) => {
                let port = structure.fields.iter().find(|port| *port.name == *by)?;
                let said = port.in_row(row);
                let found = choices.iter().find(|(choice, _)| match (choice, said) {
                    (Choice::Whole(held), Literal::Integer(value)) => held == value,
                    (Choice::Word(held), Literal::Text(value)) => **value == **held,
                    _ => false,
                });
                found.map(|(_, link)| *link)
            }
        }
    }

    /// The names its cell of `row` gives: one, which may be empty, or those it lists.
    pub fn names_in<'a>(&self, structure: &'a Structure, row: &'a Literal) -> Vec<&'a str> {
        let port = structure
            .fields
            .iter()
            .find(|port| *port.name == *self.field);
        let Some(Literal::Text(text)) = port.map(|port| port.in_row(row)) else {
            return Vec::new();
        };
        match self.names {
            Names::Several(_) => {
                let parts = text.split(',').map(str::trim);
                parts.filter(|part| !part.is_empty()).collect()
            }
            Names::One(_) | Names::Chosen(..) => Vec::from([&**text]),
        }
    }
}

/// Every name a row of the table of `structure` gives, with what it names.
pub fn named_cells<'a>(
    structure: &'a Structure,
    row: &'a Literal,
) -> impl Iterator<Item = (Link, &'a str)> {
    let held = RELATIONS.iter().filter(|held| *structure.name == *held.of);
    held.filter_map(move |held| Some((held, held.link(structure, row)?)))
        .flat_map(move |(held, link)| {
            let names = held.names_in(structure, row).into_iter();
            names.map(move |name| (link, name))
        })
}

/// The functions the tables declared here name.
pub fn functions_named(symbols: &Symbols) -> Calculations {
    let mut found = Calculations::new();
    for content in &symbols.contents {
        let Held::Table(table) = &content.what else {
            continue;
        };
        let structure = symbols.structure(table.of);
        let Some(structure) = structure.filter(|_| table.source.is_here()) else {
            continue;
        };
        for row in &table.rows {
            for (link, name) in named_cells(structure, &row.value) {
                if let Target::Function(role) = link.to
                    && !name.is_empty()
                {
                    found.insert((role, name.into()));
                }
            }
        }
    }
    found
}
