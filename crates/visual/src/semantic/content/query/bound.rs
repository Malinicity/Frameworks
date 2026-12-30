//! The numbers of a query that are read from table cells.

use super::{Query, QueryField, TestPart};
use crate::semantic::content::{CellRef, ContentError};

impl Query {
    /// The cell the number of `field` is read from.
    #[must_use]
    pub fn cell(&self, field: QueryField) -> Option<&CellRef> {
        let found = self.bound.iter().find(|(held, _)| *held == field);
        found.map(|(_, cell)| cell)
    }

    /// What `field` says: its cell, or else `number` as written.
    #[must_use]
    pub fn said(&self, field: QueryField, number: String) -> String {
        self.cell(field).map_or(number, CellRef::shown)
    }

    /// Set a number as a document says it, without asking whether the query
    /// could run: the whole query is checked with the document.
    pub(crate) fn take(&mut self, field: QueryField, text: &str) -> Result<(), ContentError> {
        if text.starts_with('@') {
            return self.bind(field, text);
        }
        match field {
            QueryField::Number(at) => self.generator.set(at, text),
            QueryField::Test(at, part) => {
                let test = self.tests.get_mut(at).ok_or(ContentError::QueryTest)?;
                test.set(part, text)
            }
            QueryField::Amount => self.pick.set_amount(text),
            _ => Err(ContentError::QueryTest),
        }
    }

    pub(super) fn unbind(&mut self, field: QueryField) {
        self.bound.retain(|(held, _)| *held != field);
    }

    /// Whether a number of the generator waits for its cell.
    pub(super) fn shape_is_bound(&self) -> bool {
        let number = |(held, _): &(QueryField, CellRef)| matches!(held, QueryField::Number(_));
        self.bound.iter().any(number)
    }

    /// Whether the range of the test at `at` waits for a cell.
    pub(super) fn range_is_bound(&self, at: usize) -> bool {
        let low = self.cell(QueryField::Test(at, TestPart::Low));
        low.is_some() || self.cell(QueryField::Test(at, TestPart::High)).is_some()
    }

    /// Read `field`, a number, from the cell `text` names.
    pub(super) fn bind(&mut self, field: QueryField, text: &str) -> Result<(), ContentError> {
        let numbered = match field {
            QueryField::Number(at) => self.generator.numbers().nth(at).is_some(),
            QueryField::Test(at, TestPart::Low | TestPart::High | TestPart::Weight) => {
                at < self.tests.len()
            }
            QueryField::Amount => self.pick.amount().is_some(),
            _ => false,
        };
        let cell = CellRef::of(text).filter(|_| numbered);
        let cell = cell.ok_or(ContentError::QueryTest)?;
        self.unbind(field);
        self.bound.push((field, cell));
        self.bound.sort_by_key(|(held, _)| *held);
        Ok(())
    }

    /// Keep each cell with its test when the test at `at` leaves, or changes
    /// places with `other`.
    pub(super) fn moved_cells(&mut self, at: usize, other: Option<usize>) {
        if other.is_none() {
            self.bound
                .retain(|(held, _)| !matches!(held, QueryField::Test(test, _) if *test == at));
        }
        for (held, _) in &mut self.bound {
            if let QueryField::Test(test, _) = held {
                match other {
                    Some(other) if *test == at => *test = other,
                    Some(other) if *test == other => *test = at,
                    None if *test > at => *test -= 1,
                    _ => {}
                }
            }
        }
        self.bound.sort_by_key(|(held, _)| *held);
    }
}
