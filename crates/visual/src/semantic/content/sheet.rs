//! Rows read from the text a spreadsheet exports: values between commas,
//! semicolons or tabs, with the names of the fields in the first row.

use super::{ContentError, MAX_ROWS, Row, Table, is_row_name};
use crate::graph::{Literal, LiteralError, SymbolId};
use crate::semantic::{Port, Symbols};
use std::collections::BTreeSet;

/// Most faults that are told of one text.
const MAX_FAULTS: usize = 100;

/// What is wrong with a cell. Rows count from one, as a spreadsheet numbers
/// them, so the names of the fields are in the first.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CellError {
    pub row: usize,
    /// The field, or what is written where its name goes.
    pub column: Box<str>,
    pub fault: CellFault,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellFault {
    /// The text has no row with the names of the fields.
    Nothing,
    /// A quotation mark that is not closed, or text after it is.
    Quote,
    UnknownField,
    RepeatedField,
    /// More cells than fields are named.
    Spare,
    Row(ContentError),
    Value(LiteralError),
}

impl CellFault {
    pub const fn message(self) -> &'static str {
        match self {
            Self::Nothing => "The first row needs the names of the fields.",
            Self::Quote => "A quoted cell is not closed, or goes on after its closing mark.",
            Self::UnknownField => "The structure of the table has no field with this name.",
            Self::RepeatedField => "Another column has this field.",
            Self::Spare => "This cell is past the last column with a name.",
            Self::Row(error) => error.message(),
            Self::Value(error) => error.message(),
        }
    }
}

/// The value a row states itself for a field.
fn stated(row: &Literal, field: SymbolId) -> Option<&Literal> {
    let Literal::Record { fields, .. } = row else {
        return None;
    };
    let mut fields = fields.iter();
    fields.find(|(id, _)| *id == field).map(|(_, held)| held)
}

impl Port {
    /// What the value of a row gives for this field: its own, or the one declared. Every
    /// reader of a cell asks here.
    pub fn in_row<'a>(&'a self, row: &'a Literal) -> &'a Literal {
        stated(row, self.id).map_or(&self.default, |held| held)
    }
}

impl Row {
    /// What it gives for `field`: its own value, or the one declared.
    pub fn cell<'a>(&'a self, field: &'a Port) -> &'a Literal {
        field.in_row(&self.value)
    }

    /// The value it states itself for a field.
    pub fn own(&self, field: SymbolId) -> Option<&Literal> {
        stated(&self.value, field)
    }

    /// State the value of a field, or leave it to its declaration.
    pub fn set(&mut self, field: SymbolId, value: Option<Literal>) {
        let Literal::Record { fields, .. } = &mut self.value else {
            return;
        };
        let mut held = Vec::from(std::mem::take(fields));
        held.retain(|(id, _)| *id != field);
        held.extend(value.map(|value| (field, value)));
        held.sort_by_key(|(id, _)| *id);
        *fields = held.into();
    }
}

/// The cells of a text, one row at a time.
struct Cells<'a> {
    rest: &'a str,
    mark: char,
}

impl Cells<'_> {
    /// The next row, or nothing at the end of the text.
    fn row(&mut self) -> Option<Result<Vec<String>, Vec<String>>> {
        if self.rest.is_empty() {
            return None;
        }
        let mut cells = Vec::new();
        loop {
            let mut cell = String::new();
            let quoted = self.rest.starts_with('"');
            let closed = match self.rest.strip_prefix('"') {
                Some(rest) => {
                    self.rest = rest;
                    self.quoted(&mut cell)
                }
                None => true,
            };
            let end = self.rest.find([self.mark, '\n']);
            let (plain, rest) = match end.and_then(|end| self.rest.split_at_checked(end)) {
                Some(parts) => parts,
                None => (self.rest, ""),
            };
            let plain = plain.strip_suffix('\r').map_or(plain, |plain| plain);
            let whole = closed && (!quoted || plain.trim().is_empty());
            if !quoted {
                cell.push_str(plain);
            }
            cells.push(cell);
            self.rest = rest;
            if !whole {
                return Some(Err(cells));
            }
            let mut rest = rest.chars();
            let next = rest.next();
            self.rest = rest.as_str();
            if next != Some(self.mark) {
                return Some(Ok(cells));
            }
        }
    }

    /// The text up to the closing mark. Two marks together are one of them.
    fn quoted(&mut self, cell: &mut String) -> bool {
        while let Some((text, rest)) = self.rest.split_once('"') {
            cell.push_str(text);
            self.rest = rest;
            match rest.strip_prefix('"') {
                Some(rest) => {
                    cell.push('"');
                    self.rest = rest;
                }
                None => return true,
            }
        }
        cell.push_str(std::mem::take(&mut self.rest));
        false
    }
}

/// What separates the cells: a program that writes decimals with a comma
/// separates them with semicolons.
fn mark(text: &str) -> char {
    let first = text.lines().next().into_iter().flat_map(str::chars);
    let mut quoted = false;
    let mut counts = [(',', 0_usize), (';', 0), ('\t', 0)];
    for letter in first {
        quoted ^= letter == '"';
        for (mark, count) in &mut counts {
            *count += usize::from(!quoted && letter == *mark);
        }
    }
    let most = counts.into_iter().rev().max_by_key(|(_, count)| *count);
    most.map_or(',', |(mark, _)| mark)
}

impl Symbols {
    /// The rows `text` has for a table, or everything that is wrong with it.
    /// The first column names the rows, and an empty cell leaves the field as
    /// its structure declares it.
    pub fn read_rows(&self, table: &Table, text: &str) -> Result<Vec<Row>, Vec<CellError>> {
        let text = text.strip_prefix('\u{feff}').map_or(text, |rest| rest);
        let mut faults = Vec::new();
        let mut cells = Cells {
            rest: text,
            mark: mark(text),
        };
        let fault = |row: usize, column: &str, fault| CellError {
            row,
            column: column.into(),
            fault,
        };
        let heads = match cells.row() {
            Some(Ok(heads)) => heads,
            Some(Err(_)) => return Err(vec![fault(1, "", CellFault::Quote)]),
            None => return Err(vec![fault(1, "", CellFault::Nothing)]),
        };
        let declared = self.structure(table.of);
        let declared = declared.map_or(&[][..], |held| held.fields.as_slice());
        let mut fields: Vec<Option<&Port>> = Vec::new();
        for head in heads.iter().skip(1) {
            let found = declared.iter().find(|field| *field.name == *head.trim());
            let told = match found {
                None => Some(CellFault::UnknownField),
                Some(_) if fields.contains(&found) => Some(CellFault::RepeatedField),
                Some(_) => None,
            };
            faults.extend(told.map(|told| fault(1, head, told)));
            fields.push(found);
        }
        let first = heads.first().map_or("", |head| head.trim());
        let mut rows = Vec::new();
        let mut names = BTreeSet::new();
        for (at, held) in (2..).zip(std::iter::from_fn(|| cells.row())) {
            if faults.len() >= MAX_FAULTS {
                break;
            }
            let held = match held {
                Ok(held) => held,
                Err(held) => {
                    let column = heads.get(held.len().saturating_sub(1));
                    let column = column.map_or("", String::as_str);
                    faults.push(fault(at, column, CellFault::Quote));
                    break;
                }
            };
            // What a spreadsheet leaves below the last row with something.
            if held.iter().all(|cell| cell.trim().is_empty()) {
                continue;
            }
            let name = held.first().map_or("", |name| name.trim());
            if rows.len() >= MAX_ROWS {
                let told = CellFault::Row(ContentError::TooManyRows);
                faults.push(fault(at, first, told));
                break;
            }
            let told = if !is_row_name(name) {
                Some(ContentError::RowName)
            } else if !names.insert(String::from(name)) {
                Some(ContentError::RepeatedRow)
            } else {
                None
            };
            faults.extend(told.map(|told| fault(at, first, CellFault::Row(told))));
            let mut row = Row {
                name: name.into(),
                value: Literal::Record {
                    of: table.of,
                    fields: Box::default(),
                },
            };
            for (place, cell) in held.iter().enumerate().skip(1) {
                let blank = cell.trim().is_empty();
                match fields.get(place - 1) {
                    None if !blank => faults.push(fault(at, cell, CellFault::Spare)),
                    Some(Some(field)) if !blank => match self.parse_value(field.ty(), cell) {
                        Ok(value) => row.set(field.id, Some(value)),
                        Err(error) => {
                            faults.push(fault(at, &field.name, CellFault::Value(error)));
                        }
                    },
                    _ => {}
                }
            }
            rows.push(row);
        }
        if faults.is_empty() {
            Ok(rows)
        } else {
            faults.truncate(MAX_FAULTS);
            Err(faults)
        }
    }
}
