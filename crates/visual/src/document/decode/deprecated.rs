//! The members their authors no longer want used:
//! `deprecated <id> "<what to use instead>"`.

use super::super::FormatError;
use super::Problem;
use super::lines::Line;
use super::symbols::identity;
use crate::semantic::Symbols;

pub(super) fn read(mut line: Line<'_>, symbols: &mut Symbols) -> Result<(), FormatError> {
    let id = identity(&mut line)?;
    let note = line.text()?.into_boxed_str();
    line.finish()?;
    let variable = symbols.variables.iter_mut().find(|item| item.id == id);
    let slot = match variable {
        Some(variable) => Some(&mut variable.deprecated),
        None => {
            let function = symbols.functions.iter_mut().find(|item| item.id == id);
            function.map(|function| &mut function.deprecated)
        }
    };
    let slot = slot.filter(|slot| slot.is_none());
    *slot.ok_or(line.fail(Problem::Malformed))? = Some(note);
    Ok(())
}
