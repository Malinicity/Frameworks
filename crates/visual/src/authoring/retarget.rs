//! Dialogues and state trees name a row of a table by its name. When the table gets
//! other rows, what named one goes on naming it: a row renamed where it stands is the
//! same row, and one that is named is not taken out.

use super::StructureError;
use crate::semantic::{Held, RowKind, RowRef, Table};
use std::collections::{BTreeMap, BTreeSet};

/// What became of the rows of one kind of table.
pub(super) struct Moved {
    kind: Option<RowKind>,
    /// The rows that got another name, from the old one to the new one.
    renamed: BTreeMap<Box<str>, Box<str>>,
    /// The names of the rows that are gone.
    removed: BTreeSet<Box<str>>,
}

impl Moved {
    /// A row is the one of its name. A row renamed where it stood, among as many
    /// rows as before, is the same row.
    pub(super) fn new(table: &str, before: &Table, after: &Table) -> Self {
        let holds = |held: &Table, name: &str| held.rows.iter().any(|row| *row.name == *name);
        let same_count = before.rows.len() == after.rows.len();
        let mut renamed = BTreeMap::new();
        let mut removed = BTreeSet::new();
        for (at, row) in before.rows.iter().enumerate() {
            if holds(after, &row.name) {
                continue;
            }
            let now = after.rows.get(at);
            match now.filter(|now| same_count && !holds(before, &now.name)) {
                Some(now) => {
                    renamed.insert(row.name.clone(), now.name.clone());
                }
                None => {
                    removed.insert(row.name.clone());
                }
            }
        }
        let kind = RowKind::of(table);
        Self {
            kind,
            renamed,
            removed,
        }
    }

    /// Every row of this kind that a dialogue or a state tree names.
    pub(super) fn follow(&self, what: &mut Held) -> Result<(), StructureError> {
        what.each_row::<StructureError>(&mut |_, kind, row| {
            let RowRef::Named(name) = row else {
                return Ok(());
            };
            if self.kind != Some(kind) {
                return Ok(());
            }
            if let Some(now) = self.renamed.get(name) {
                name.clone_from(now);
            } else if self.removed.contains(name) {
                return Err(StructureError::RowNamed);
            }
            Ok(())
        })
    }
}
