//! What `@Table.Row.column` cells read: the tables of a document by name, their
//! rows and columns. A cell goes on reading the same row and column when they get
//! other names, and what a cell reads is not taken out.

use super::StructureError;
use super::retarget::moved;
use crate::graph::SymbolId;
use crate::semantic::relations::{CellPart, SOURCE_CELL_PORT, TARGET_CELL_PORT};
use crate::semantic::{CellRef, Function, Held, Symbols};

/// One table as cells name it.
#[derive(Clone, Debug)]
struct Sheet {
    id: SymbolId,
    name: Box<str>,
    rows: Vec<Box<str>>,
    columns: Vec<(SymbolId, Box<str>)>,
}

/// The tables of one document that declares them.
#[derive(Clone, Debug, Default)]
pub(super) struct Book {
    sheets: Vec<Sheet>,
}

/// What got another name in one table, which another document may read.
pub(super) type Renames = Vec<(CellPart<Box<str>>, Box<str>, Box<str>)>;

impl Sheet {
    fn reads(&self, cell: &CellRef) -> bool {
        self.name == cell.table
            && self.rows.contains(&cell.row)
            && self.columns.iter().any(|(_, name)| *name == cell.column)
    }
}

impl Book {
    pub(super) fn of(symbols: &Symbols) -> Self {
        let sheets = symbols.contents.iter().filter_map(|content| {
            let table = content.table().filter(|table| table.source.is_here())?;
            let structure = symbols.structure(table.of);
            let fields = structure.into_iter().flat_map(|held| &held.fields);
            Some(Sheet {
                id: content.id,
                name: content.name.clone(),
                rows: table.rows.iter().map(|row| row.name.clone()).collect(),
                columns: fields.map(|port| (port.id, port.name.clone())).collect(),
            })
        });
        Self {
            sheets: sheets.collect(),
        }
    }

    /// Add the tables of another document.
    pub(super) fn join(&mut self, other: &Self) {
        self.sheets.extend_from_slice(&other.sheets);
    }

    /// Whether some table holds what the cell reads.
    pub(super) fn reads(&self, cell: &CellRef) -> bool {
        self.sheets.iter().any(|sheet| sheet.reads(cell))
    }

    /// Whether it declares `name` in the sense of `part`.
    pub(super) fn declares(&self, part: CellPart<&str>, name: &str) -> bool {
        self.sheets.iter().any(|sheet| match part {
            CellPart::Table => *sheet.name == *name,
            CellPart::Row(table) => {
                *sheet.name == *table && sheet.rows.iter().any(|row| **row == *name)
            }
            CellPart::Column(table) => {
                *sheet.name == *table && sheet.columns.iter().any(|(_, held)| **held == *name)
            }
        })
    }

    /// Whether `now` holds every table, row and column of these.
    pub(super) fn kept_by(&self, now: &Self) -> bool {
        self.sheets.iter().all(|sheet| {
            let rows = sheet.rows.iter();
            let columns = sheet.columns.iter();
            now.declares(CellPart::Table, &sheet.name)
                && rows
                    .into_iter()
                    .all(|row| now.declares(CellPart::Row(&sheet.name), row))
                && columns
                    .into_iter()
                    .all(|(_, held)| now.declares(CellPart::Column(&sheet.name), held))
        })
    }

    /// The rows and columns that have another name in `now`, by the name their
    /// table has there.
    pub(super) fn renames(&self, now: &Self) -> Renames {
        let mut found = Renames::new();
        for sheet in &self.sheets {
            let Some(then) = now.sheets.iter().find(|held| held.id == sheet.id) else {
                continue;
            };
            let (renamed, _) = moved(&sheet.rows, &then.rows);
            for (old, new) in renamed {
                found.push((CellPart::Row(then.name.clone()), old, new));
            }
            for (id, old) in &sheet.columns {
                let new = then.columns.iter().find(|(held, _)| held == id);
                if let Some((_, new)) = new.filter(|(_, new)| new != old) {
                    let part = CellPart::Column(then.name.clone());
                    found.push((part, old.clone(), new.clone()));
                }
            }
        }
        found
    }

    /// The name `now` gives what `cell` reads here; none when it read nothing.
    fn moved_cell(&self, now: &Self, cell: &CellRef) -> Result<Option<CellRef>, StructureError> {
        let Some(sheet) = self.sheets.iter().find(|sheet| sheet.reads(cell)) else {
            return Ok(None);
        };
        let taken = StructureError::CellNamed;
        let then = now.sheets.iter().find(|held| held.id == sheet.id);
        let then = then.ok_or(taken)?;
        let row = if then.rows.contains(&cell.row) {
            cell.row.clone()
        } else {
            let (renamed, _) = moved(&sheet.rows, &then.rows);
            renamed.get(&cell.row).ok_or(taken)?.clone()
        };
        let mut columns = sheet.columns.iter();
        let column = columns.find(|(_, name)| *name == cell.column);
        let column = column.and_then(|(id, _)| then.columns.iter().find(|(held, _)| held == id));
        let (_, column) = column.ok_or(taken)?;
        Ok(Some(CellRef {
            table: then.name.clone(),
            row,
            column: column.clone(),
        }))
    }
}

/// The prefix and the cell of the name of an input that reads a table cell.
fn port_cell(name: &str) -> Option<(&'static str, CellRef)> {
    let prefixes = [SOURCE_CELL_PORT, TARGET_CELL_PORT];
    prefixes
        .into_iter()
        .find_map(|prefix| Some((prefix, CellRef::of_port(name.strip_prefix(prefix)?)?)))
}

/// The cells the inputs of a function read.
pub(super) fn input_cells(function: &Function) -> impl Iterator<Item = CellRef> {
    let inputs = function.inputs.iter();
    inputs.filter_map(|port| Some(port_cell(&port.name)?.1))
}

/// Rename the inputs that read a cell which `change` gives another name.
fn each_input(
    functions: &mut [Function],
    mut change: impl FnMut(&mut CellRef) -> Result<(), StructureError>,
) -> Result<(), StructureError> {
    for port in functions.iter_mut().flat_map(|held| &mut held.inputs) {
        let Some((prefix, mut cell)) = port_cell(&port.name) else {
            continue;
        };
        let was = cell.clone();
        change(&mut cell)?;
        if cell != was {
            port.name = [prefix, &cell.port_form()].concat().into();
        }
    }
    Ok(())
}

/// Make the cells of `after` read what they read in `before`, or refuse.
pub(super) fn follow(before: &Symbols, after: &mut Symbols) -> Result<(), StructureError> {
    let was = Book::of(before);
    let now = Book::of(after);
    let moved = |cell: &mut CellRef| {
        if let Some(then) = was.moved_cell(&now, cell)? {
            if then != *cell && !CellRef::says(&then.row) {
                return Err(StructureError::CellUnsaid);
            }
            *cell = then;
        }
        Ok(())
    };
    for content in &mut after.contents {
        content.what.each_cell(&mut |cell| moved(cell))?;
    }
    each_input(&mut after.functions, moved)
}

/// Rename in the cells of `symbols` what another reading calls `old`, or refuse.
pub(super) fn rename(
    symbols: &mut Symbols,
    part: CellPart<&str>,
    old: &str,
    new: &str,
) -> Result<(), StructureError> {
    rename_all(symbols, &[(part, old, new)])
}

/// The same for several names at once: each is matched against what the cell said
/// before any of them, so names that trade places stay apart. A cell is never
/// given a name it could not be read back with.
pub(super) fn rename_all(
    symbols: &mut Symbols,
    renames: &[(CellPart<&str>, &str, &str)],
) -> Result<(), StructureError> {
    let renamed = |cell: &mut CellRef| {
        let was = cell.clone();
        for &(part, old, new) in renames {
            let (held, said) = match part {
                CellPart::Table => (Some(&mut cell.table), &was.table),
                CellPart::Row(table) => ((*was.table == *table).then_some(&mut cell.row), &was.row),
                CellPart::Column(table) => (
                    (*was.table == *table).then_some(&mut cell.column),
                    &was.column,
                ),
            };
            if let Some(held) = held.filter(|_| **said == *old) {
                if !CellRef::says(new) {
                    return Err(StructureError::CellUnsaid);
                }
                *held = new.into();
            }
        }
        Ok(())
    };
    for content in &mut symbols.contents {
        content.what.each_cell(&mut |cell| renamed(cell))?;
    }
    each_input(&mut symbols.functions, renamed)
}

/// Every cell a content reads.
pub(super) fn cells(what: &Held) -> Vec<CellRef> {
    let mut found = Vec::new();
    what.clone().visit_cells(|cell| found.push(cell.clone()));
    found
}
