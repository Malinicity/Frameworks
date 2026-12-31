//! Refusing what a linked field names and the table of its structure does not have.
//! The rows are those of the whole project, so a table may name rows of a table
//! of another document.

use crate::ir::{Const, Declared, Program, Qual};
use crate::refusal::{Gathered, Reason, Refusal};

const NO_TABLE: &str = "A field names the rows of a structure that has no table.";
const SEVERAL: &str =
    "A field names the rows of a structure that has several tables: it names those of one.";
const MISSING: &str = "A row names in a linked field a row that the linked table does not have.";

/// The one table whose rows the fields linked to `of` name.
pub(crate) fn target(program: &Program, of: Qual) -> Result<&Declared, &'static str> {
    let mut tables = program.declared.iter().filter(|held| held.of == of);
    let first = tables.next().ok_or(NO_TABLE)?;
    if tables.next().is_some() {
        return Err(SEVERAL);
    }
    Ok(first)
}

/// Gather every row of every table that names a row its linked table does not have.
pub(crate) fn check(program: &Program, found: &mut Gathered) {
    for table in &program.declared {
        for (at, (_, value)) in (1..).zip(&table.rows) {
            if let Err(why) = named(program, value) {
                let why = match why {
                    MISSING => Reason::TableContent {
                        why,
                        field: false,
                        at,
                    },
                    _ => Reason::GameContent(why),
                };
                // A linked table that could not be read is missing for that reason.
                if program.unreadable.is_none() {
                    found.add(Refusal::at(why, table.origin.clone()));
                }
                break;
            }
        }
    }
}

/// Whether every linked field anywhere inside `value` names what is there.
fn named(program: &Program, value: &Const) -> Result<(), &'static str> {
    match value {
        Const::Record(of, held) => {
            let fields = program.structure(*of).map(|item| &item.fields);
            for (field, held) in fields.into_iter().flatten().zip(held) {
                match field.rows {
                    Some(of) => cell(target(program, of)?, held)?,
                    None => named(program, held)?,
                }
            }
            Ok(())
        }
        Const::List(_, items) | Const::Set(_, items) => {
            items.iter().try_for_each(|item| named(program, item))
        }
        Const::Map(_, _, entries) => entries.iter().try_for_each(|(key, held)| {
            named(program, key)?;
            named(program, held)
        }),
        _ => Ok(()),
    }
}

/// A text names a row of `table` or, empty, none; each text of a collection names one.
fn cell(table: &Declared, value: &Const) -> Result<(), &'static str> {
    let has = |name: &str| table.rows.iter().any(|(row, _)| row == name);
    let fits = match value {
        Const::Text(name) => name.is_empty() || has(name),
        Const::List(_, items) | Const::Set(_, items) => items
            .iter()
            .all(|item| matches!(item, Const::Text(name) if has(name))),
        _ => false,
    };
    if fits { Ok(()) } else { Err(MISSING) }
}
