//! What an import record holds of the class it refers to.

use super::super::names::canonical;
use super::super::values::read_typed;
use super::super::{Dialect, FormatError, Problem};
use super::lines::{Line, Lines};
use super::{admit, reserve};
use crate::document::DocumentId;
use crate::graph::SymbolId;
use crate::semantic::{
    Access, Import, MAX_PARAMETERS, MAX_SYMBOLS, Origin, Passing, Port, Purity, Receiver, Shape,
    Taken, TakenPort, Visibility,
};

fn document(line: &mut Line<'_>) -> Result<DocumentId, FormatError> {
    let document = line.word()?.strip_prefix("document=");
    let document = document.filter(|digits| digits.len() == 32);
    let document = document.and_then(|digits| u128::from_str_radix(digits, 16).ok());
    Ok(DocumentId::new(
        document.ok_or(line.fail(Problem::Malformed))?,
    ))
}

/// What an import is of: a class, or the functions that belong to none.
pub(super) fn of(
    line: &mut Line<'_>,
    dialect: Dialect,
) -> Result<(DocumentId, Option<SymbolId>), FormatError> {
    let mut ahead = line.clone();
    let from = document(&mut ahead)?;
    if dialect.engine() && ahead.word()? == "library" {
        *line = ahead;
        return Ok((from, None));
    }
    let origin = origin(line)?;
    Ok((origin.document, Some(origin.symbol)))
}

/// The declaration of another document a record names: `document=<id>
/// symbol=<id>`.
pub(super) fn origin(line: &mut Line<'_>) -> Result<Origin, FormatError> {
    let document = document(line)?;
    let symbol = SymbolId::new(line.assignment("symbol=")?);
    Ok(Origin { document, symbol })
}

/// The words between a member's identities and its name.
fn traits(
    line: &mut Line<'_>,
    dialect: Dialect,
) -> Result<(Visibility, Purity, Receiver, bool), FormatError> {
    let mut visibility = Visibility::Public;
    let mut purity = Purity::Impure;
    let mut receiver = Receiver::Instance;
    let mut remote = false;
    while !line.at_text() {
        match line.word()? {
            "protected" => visibility = Visibility::Protected,
            "pure" => purity = Purity::Pure,
            "static" => receiver = Receiver::Static,
            "remote" if dialect.engine() => remote = true,
            _ => return Err(line.fail(Problem::Malformed)),
        }
    }
    Ok((visibility, purity, receiver, remote))
}

fn port(mut line: Line<'_>, dialect: Dialect) -> Result<TakenPort, FormatError> {
    let word = line.word()?;
    let origin = canonical(word).ok_or(line.fail(Problem::Malformed))?;
    let id = SymbolId::new(line.parse()?);
    let name = line.text()?.into_boxed_str();
    let default = read_typed(&mut line, dialect)?;
    let mut taken = TakenPort::plain(SymbolId::new(origin), Port { id, name, default });
    while !line.is_done() {
        let malformed = line.fail(Problem::Malformed);
        match line.word()? {
            _ if !dialect.engine() => return Err(malformed),
            "optional" => taken.optional = true,
            word => taken.passing = Passing::of_word(word).ok_or(malformed)?,
        }
    }
    Ok(taken)
}

/// Read the records between an import that says `taken` and its `end import`.
pub(super) fn interface(
    import: &mut Import,
    lines: &mut Lines<'_>,
    dialect: Dialect,
) -> Result<(), FormatError> {
    loop {
        let mut line = lines.required()?;
        let word = line.word()?;
        match word {
            "ancestor" => {
                admit(&line, import.lineage.len(), MAX_SYMBOLS)?;
                reserve(&mut import.lineage, line.number())?;
                import.lineage.push(origin(&mut line)?);
                line.finish()?;
            }
            "implements" if dialect.engine() => {
                admit(&line, import.implements.len(), MAX_SYMBOLS)?;
                reserve(&mut import.implements, line.number())?;
                import.implements.push(origin(&mut line)?);
                line.finish()?;
            }
            "engine" if dialect.engine() => {
                admit(&line, import.roots.len(), MAX_SYMBOLS)?;
                reserve(&mut import.roots, line.number())?;
                import.roots.push(line.text()?.into_boxed_str());
                line.finish()?;
            }
            "withheld" => {
                admit(&line, import.withheld.len(), MAX_SYMBOLS)?;
                reserve(&mut import.withheld, line.number())?;
                import.withheld.push(line.text()?.into_boxed_str());
                line.finish()?;
            }
            "variable" | "function" | "signal" | "constant" => {
                admit(&line, import.members.len(), MAX_SYMBOLS)?;
                reserve(&mut import.members, line.number())?;
                let taken = member(word, line, lines, dialect)?;
                import.members.push(taken);
            }
            "end" => {
                line.keyword("import")?;
                return line.finish();
            }
            _ => return Err(line.fail(Problem::Malformed)),
        }
    }
}

fn member(
    word: &str,
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    dialect: Dialect,
) -> Result<Taken, FormatError> {
    let id = SymbolId::new(head.parse()?);
    let origin = origin(&mut head)?;
    let access = match word {
        "variable" => match head.word()? {
            "mutable" => Some(Access::ReadWrite),
            "readonly" => Some(Access::ReadOnly),
            _ => return Err(head.fail(Problem::Malformed)),
        },
        _ => None,
    };
    let (visibility, purity, receiver, remote) = traits(&mut head, dialect)?;
    let name = head.text()?.into_boxed_str();
    let shape = match access {
        Some(access) => Shape::Variable {
            default: read_typed(&mut head, dialect)?,
            access,
        },
        None if word == "constant" => Shape::Constant(read_typed(&mut head, dialect)?),
        None if word == "function" => Shape::Function {
            purity,
            inputs: Vec::new(),
            outputs: Vec::new(),
        },
        None => Shape::Signal {
            parameters: Vec::new(),
        },
    };
    head.finish()?;
    let mut taken = Taken {
        id,
        origin,
        name,
        visibility,
        receiver,
        remote,
        shape,
    };
    ports(word, &mut taken.shape, lines, dialect)?;
    Ok(taken)
}

/// Read the ports of a member that has them, up to the end of its record.
pub(super) fn ports(
    word: &str,
    shape: &mut Shape,
    lines: &mut Lines<'_>,
    dialect: Dialect,
) -> Result<(), FormatError> {
    if shape.value().is_some() {
        return Ok(());
    }
    loop {
        let mut line = lines.required()?;
        let ports = match (line.word()?, &mut *shape) {
            (
                "input",
                Shape::Function {
                    inputs, outputs, ..
                },
            ) if outputs.is_empty() => inputs,
            ("output", Shape::Function { outputs, .. }) => outputs,
            ("input", Shape::Signal { parameters }) => parameters,
            ("end", _) => {
                line.keyword(word)?;
                return line.finish();
            }
            _ => return Err(line.fail(Problem::Malformed)),
        };
        admit(&line, ports.len(), MAX_PARAMETERS)?;
        reserve(ports, line.number())?;
        ports.push(port(line, dialect)?);
    }
}
