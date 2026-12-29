//! Records of classes: what each is, and the beginnings it gives to what it
//! inherits.

use super::super::values::read_typed;
use super::super::{Dialect, FormatError, Problem};
use super::lines::Line;
use super::symbols::{identity, reference};
use super::{admit, reserve};
use crate::semantic::{Class, ClassSort, MAX_SYMBOLS, Symbols};

pub(super) fn class(
    mut line: Line<'_>,
    symbols: &mut Symbols,
    dialect: Dialect,
) -> Result<(), FormatError> {
    let id = identity(&mut line)?;
    let mut class = Class::new(id, line.text()?.into_boxed_str());
    while !line.is_done() {
        let word = line.word()?;
        match word.strip_prefix("base=") {
            Some(base) if class.base.is_none() && class.sort == ClassSort::Concrete => {
                class.base = Some(reference(&line, base)?);
            }
            None if dialect.abilities() && word == "ability" && !class.ability => {
                class.ability = true;
            }
            None if dialect.engine() && class.sort == ClassSort::Concrete => {
                class.sort = match word {
                    "abstract" => ClassSort::Abstract,
                    "interface" => ClassSort::Interface,
                    _ => return Err(line.fail(Problem::Malformed)),
                };
            }
            _ => return Err(line.fail(Problem::Malformed)),
        }
    }
    reserve(&mut symbols.classes, line.number())?;
    symbols.classes.push(class);
    Ok(())
}

/// An interface the class before it has.
pub(super) fn implements(mut line: Line<'_>, symbols: &mut Symbols) -> Result<(), FormatError> {
    let interface = identity(&mut line)?;
    let misplaced = line.fail(Problem::Malformed);
    line.finish()?;
    let class = symbols.classes.last_mut().ok_or(misplaced)?;
    admit(&line, class.implements.len(), MAX_SYMBOLS)?;
    reserve(&mut class.implements, line.number())?;
    class.implements.push(interface);
    Ok(())
}

/// Another beginning for a variable the class before it inherits.
pub(super) fn start(
    mut line: Line<'_>,
    symbols: &mut Symbols,
    dialect: Dialect,
) -> Result<(), FormatError> {
    let member = identity(&mut line)?;
    let value = read_typed(&mut line, dialect)?;
    let misplaced = line.fail(Problem::Malformed);
    line.finish()?;
    let class = symbols.classes.last_mut().ok_or(misplaced)?;
    admit(&line, class.defaults.len(), MAX_SYMBOLS)?;
    reserve(&mut class.defaults, line.number())?;
    class.defaults.push((member, value));
    Ok(())
}
