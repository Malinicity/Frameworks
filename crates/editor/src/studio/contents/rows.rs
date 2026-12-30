//! The rows of a table, one of them chosen at a time.

use crate::studio::Studio;
use visual::authoring::Refactor;
use visual::graph::{Literal, SymbolId};
use visual::semantic::relations::Subject;
use visual::semantic::{Held, Row, Symbols, Table};

/// A part of the open row that is typed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Part {
    Name,
    Cell(SymbolId),
}

#[derive(Clone, Debug)]
pub enum Msg {
    Filter(String),
    /// Choose the row the Inspector edits.
    Select(usize),
    Add,
    Copy,
    Remove,
    Raise,
    Lower,
    Type(Part, String),
    Commit(Part),
    Flag(SymbolId, bool),
    /// Write a value that was chosen from a list into a cell.
    Pick(SymbolId, String),
    /// Give the structure of a table of the game the columns it lacks.
    Complete,
    /// Leave a field as its structure declares it.
    Reset(SymbolId),
    /// Choose a spreadsheet whose rows take the place of these.
    Import,
}

#[derive(Default)]
pub struct State {
    pub filter: String,
    pub open: Option<usize>,
    pub typed: Option<(Part, String)>,
}

impl State {
    /// What the field of a form shows: what is typed, or else `held`.
    pub fn text(&self, part: Part, held: impl FnOnce() -> String) -> String {
        match &self.typed {
            Some((typed, text)) if *typed == part => text.clone(),
            _ => held(),
        }
    }
}

/// `base`, or the first of `base 2`, `base 3`… that no row has.
fn free_name(table: &Table, base: &str) -> Box<str> {
    let names = (1_usize..).map(|at| match at {
        1 => String::from(base),
        at => [base, " ", &at.to_string()].concat(),
    });
    let mut free = names.filter(|name| table.row(name).is_none());
    free.next().into_iter().collect::<String>().into()
}

impl Studio {
    /// The structure of the inspected table beside the value typed for one of
    /// its fields.
    fn parsed(
        symbols: &Symbols,
        of: SymbolId,
        field: SymbolId,
        text: &str,
    ) -> Result<Literal, &'static str> {
        let held = symbols.structure(of);
        let held = held.and_then(|held| held.fields.iter().find(|port| port.id == field));
        let port = held.ok_or("The structure no longer has that field")?;
        let value = symbols.parse_value(port.ty(), text);
        value.map_err(|error| error.message())
    }

    /// Change the open row.
    /// Change the open row. Returns whether the document has the change.
    fn alter_row(&mut self, status: &'static str, change: impl FnOnce(&mut Row)) -> bool {
        let Some(open) = self.contents.rows.open else {
            return false;
        };
        self.alter(status, |held| {
            if let Held::Table(table) = held
                && let Some(row) = table.rows.get_mut(open)
            {
                change(row);
            }
            Ok(())
        })
    }

    /// Put a row in the table, and open it.
    fn insert_row(&mut self, at: usize, status: &'static str, row: Row) {
        let added = self.alter(status, |held| {
            if let Held::Table(table) = held {
                table.rows.insert(at.min(table.rows.len()), row);
            }
            Ok(())
        });
        if added {
            self.contents.rows.open = Some(at);
            self.contents.rows.filter.clear();
        }
    }

    pub(super) fn row_message(&mut self, message: Msg) {
        let Some(table) = self.content().and_then(|held| held.table()) else {
            return;
        };
        let (of, count) = (table.of, table.rows.len());
        let open = self.contents.rows.open.filter(|open| *open < count);
        let held = open.and_then(|open| table.rows.get(open));
        match message {
            Msg::Filter(text) => self.contents.rows.filter = text,
            Msg::Select(at) => {
                self.contents.rows.open = Some(at);
                self.contents.rows.typed = None;
            }
            Msg::Type(part, text) => self.contents.rows.typed = Some((part, text)),
            Msg::Add => {
                let row = Row {
                    name: free_name(table, "Row"),
                    value: Literal::Record {
                        of,
                        fields: Box::default(),
                    },
                };
                self.insert_row(count, "Row added", row);
            }
            Msg::Copy => {
                if let Some((held, open)) = held.zip(open) {
                    let row = Row {
                        name: free_name(table, &held.name),
                        value: held.value.clone(),
                    };
                    self.insert_row(open + 1, "Row duplicated", row);
                }
            }
            Msg::Remove => {
                let removed = self.alter("Row deleted · Ctrl+Z restores it", |held| {
                    if let (Held::Table(table), Some(open)) = (held, open) {
                        table.rows.remove(open);
                    }
                    Ok(())
                });
                if removed {
                    self.contents.rows.open = None;
                }
            }
            Msg::Raise => {
                if let Some(above) = open.and_then(|open| open.checked_sub(1)) {
                    self.swap_rows(above, above);
                }
            }
            Msg::Lower => {
                if let Some(open) = open.filter(|open| open + 1 < count) {
                    self.swap_rows(open, open + 1);
                }
            }
            Msg::Flag(field, value) => {
                self.alter_row("Value changed", |row| {
                    row.set(field, Some(Literal::Boolean(value)));
                });
            }
            Msg::Pick(field, chosen) => {
                self.alter_row("Value changed", |row| {
                    row.set(field, Some(Literal::Text(chosen.into())));
                });
            }
            Msg::Complete => {
                self.refactor(&Refactor::CompleteFields { id: of }, "Columns added");
            }
            Msg::Reset(field) => {
                self.contents.rows.typed = None;
                self.alter_row("Value left as declared", |row| row.set(field, None));
            }
            Msg::Commit(part) => self.commit_part(of, part),
            Msg::Import => {}
        }
    }

    /// Exchange the row at `at` with the next one, and keep `chosen` chosen.
    fn swap_rows(&mut self, at: usize, chosen: usize) {
        let moved = self.alter("Row moved", |held| {
            if let Held::Table(table) = held {
                table.rows.swap(at, at + 1);
            }
            Ok(())
        });
        if moved {
            self.contents.rows.open = Some(chosen);
        }
    }

    /// Give the open row another name, here and wherever a document of the project
    /// names it.
    fn rename_row(&mut self, name: Box<str>) {
        let content = self.content();
        let open = self.contents.rows.open;
        let found = content.zip(open).and_then(|(content, row)| {
            let table = content.table()?;
            let symbols = self.workspace.document()?.authoring().symbols();
            let structure = symbols.structure(table.of)?.name.clone();
            Some((
                (content.id, content.name.clone()),
                row,
                structure,
                table.rows.get(row)?.name.clone(),
            ))
        });
        let Some(((table, called), row, structure, old)) = found.filter(|held| held.3 != name)
        else {
            return;
        };
        let new = name.clone();
        let from = self.workspace.active.document();
        let subject = Subject::TableRow {
            of: &structure,
            table: &called,
        };
        let renamed = (subject, &*old, &*new);
        self.rename_across(from, renamed, |studio, calculations| {
            let calculations = calculations.clone();
            let refactor = Refactor::RenameRow {
                table,
                row,
                name,
                calculations,
            };
            studio.refactored(&refactor, "Row renamed").is_some()
        });
    }

    fn commit_part(&mut self, of: SymbolId, part: Part) {
        let typed = self.contents.rows.typed.as_ref();
        let Some((_, text)) = typed.filter(|(held, _)| *held == part) else {
            return;
        };
        match part {
            Part::Name => {
                let name: Box<str> = Box::from(text.trim());
                self.rename_row(name);
            }
            Part::Cell(field) => {
                let Some(document) = self.workspace.document() else {
                    return;
                };
                let symbols = document.authoring().symbols();
                match Self::parsed(symbols, of, field, text) {
                    Ok(value) => {
                        self.alter_row("Value changed", |row| row.set(field, Some(value)));
                    }
                    Err(why) => return self.refuse(why),
                }
            }
        }
        // What was refused stays typed, beside the reason.
        if self.declarations.error.is_none() {
            self.contents.rows.typed = None;
        }
    }
}
