//! Declaration records of schema 3.

use super::super::names::{TYPES, value};
use super::super::{FormatError, Problem};
use super::lines::{Line, Lines};
use super::{admit, reserve};
use crate::document::GraphId;
use crate::graph::{DataType, Literal, SymbolId};
use crate::semantic::{Access, Function, MAX_PORTS, MAX_SYMBOLS, Port, Scope, Symbols, Variable};

pub(super) fn counter(lines: &mut Lines<'_>) -> Result<u32, FormatError> {
    let mut line = lines.required()?;
    line.keyword("symbols")?;
    let next = line.assignment("next=")?;
    line.finish()?;
    Ok(next)
}

pub(super) fn literal(line: &mut Line<'_>, ty: DataType) -> Result<Literal, FormatError> {
    let malformed = line.fail(Problem::Malformed);
    if ty == DataType::Text {
        let text = line.text()?;
        return Literal::parse(ty, &text).map_err(|_| malformed);
    }
    Literal::parse(ty, line.word()?).map_err(|_| malformed)
}

fn typed(line: &mut Line<'_>) -> Result<Literal, FormatError> {
    let ty = value(&TYPES, line.word()?).ok_or(line.fail(Problem::UnknownName))?;
    literal(line, ty)
}

pub(super) fn variable(
    mut line: Line<'_>,
    lines: &Lines<'_>,
    symbols: &mut Symbols,
) -> Result<(), FormatError> {
    admit(&line, symbols.variables.len(), MAX_SYMBOLS)?;
    let id = SymbolId::new(line.parse()?);
    let place = line.word()?;
    let scope = match place.strip_prefix("local=") {
        Some(owner) => Scope::Local(SymbolId::new(
            owner.parse().map_err(|_| line.fail(Problem::Malformed))?,
        )),
        None if place == "member" => Scope::Member,
        None => return Err(line.fail(Problem::Malformed)),
    };
    let access = match line.word()? {
        "mutable" => Access::ReadWrite,
        "readonly" => Access::ReadOnly,
        _ => return Err(line.fail(Problem::Malformed)),
    };
    let name = line.text()?.into_boxed_str();
    let default = typed(&mut line)?;
    line.finish()?;
    reserve(&mut symbols.variables, lines.number())?;
    symbols.variables.push(Variable {
        id,
        name,
        default,
        access,
        scope,
    });
    Ok(())
}

pub(super) fn function(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
) -> Result<(), FormatError> {
    admit(&head, symbols.functions.len(), MAX_SYMBOLS)?;
    let id = SymbolId::new(head.parse()?);
    let graph = GraphId::new(head.assignment("graph=")?);
    head.finish()?;
    let mut function = Function {
        id,
        graph,
        inputs: Vec::new(),
        outputs: Vec::new(),
    };
    loop {
        let mut line = lines.required()?;
        let ports = match line.word()? {
            "input" if function.outputs.is_empty() => &mut function.inputs,
            "output" => &mut function.outputs,
            "end" => {
                line.keyword("function")?;
                line.finish()?;
                reserve(&mut symbols.functions, line.number())?;
                symbols.functions.push(function);
                return Ok(());
            }
            _ => return Err(line.fail(Problem::Malformed)),
        };
        admit(&line, ports.len(), MAX_PORTS)?;
        let id = SymbolId::new(line.parse()?);
        let name = line.text()?.into_boxed_str();
        let default = typed(&mut line)?;
        line.finish()?;
        reserve(ports, line.number())?;
        ports.push(Port { id, name, default });
    }
}
