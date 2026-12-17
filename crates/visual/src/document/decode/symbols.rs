//! Declaration records.

use super::super::names::canonical;
use super::super::values::read_typed;
use super::super::{Dialect, FormatError, Problem};
use super::lines::{Line, Lines};
use super::{admit, interfaces, reserve};
use crate::document::GraphId;
use crate::graph::SymbolId;
use crate::semantic::{
    Access, Carries, Case, Class, Enumeration, Function, Import, MAX_CASES, MAX_PORTS, MAX_SYMBOLS,
    Macro, Port, Purity, Scope, Signal, Structure, Symbols, Tunnel, Variable, Visibility,
};

pub(super) fn counter(lines: &mut Lines<'_>) -> Result<u32, FormatError> {
    let mut line = lines.required()?;
    line.keyword("symbols")?;
    let next = line.assignment("next=")?;
    line.finish()?;
    Ok(next)
}

fn identity(line: &mut Line<'_>) -> Result<SymbolId, FormatError> {
    Ok(SymbolId::new(line.parse()?))
}

fn reference(line: &Line<'_>, digits: &str) -> Result<SymbolId, FormatError> {
    let id = canonical(digits).ok_or(line.fail(Problem::Malformed))?;
    Ok(SymbolId::new(id))
}

/// Read the declaration that `word` opens. Records that schema 4 introduced
/// are unknown below it.
pub(super) fn declaration(
    word: &str,
    head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
    dialect: Dialect,
) -> Result<(), FormatError> {
    admit(&head, symbols.len(), MAX_SYMBOLS)?;
    match word {
        "variable" => variable(head, symbols, dialect),
        "function" => function(head, lines, symbols, dialect),
        "struct" if dialect.extended() => structure(head, lines, symbols, dialect),
        "enum" if dialect.extended() => enumeration(head, lines, symbols),
        "signal" if dialect.extended() => signal(head, lines, symbols, dialect),
        "class" if dialect.extended() => class(head, symbols),
        "import" if dialect.extended() => import(head, lines, symbols, dialect),
        "macro" if dialect.extended() => expansion(head, lines, symbols, dialect),
        _ => Err(head.fail(Problem::UnknownRecord)),
    }
}

fn visibility(word: &str) -> Option<Visibility> {
    match word {
        "protected" => Some(Visibility::Protected),
        "private" => Some(Visibility::Private),
        _ => None,
    }
}

fn variable(
    mut line: Line<'_>,
    symbols: &mut Symbols,
    dialect: Dialect,
) -> Result<(), FormatError> {
    let id = identity(&mut line)?;
    let place = line.word()?;
    let scope = if let Some(owner) = place.strip_prefix("local=") {
        Scope::Local(reference(&line, owner)?)
    } else if let Some(owner) = place.strip_prefix("class=").filter(|_| dialect.extended()) {
        Scope::Class(reference(&line, owner)?)
    } else if place == "member" {
        Scope::Member
    } else {
        return Err(line.fail(Problem::Malformed));
    };
    let access = match line.word()? {
        "mutable" => Access::ReadWrite,
        "readonly" => Access::ReadOnly,
        _ => return Err(line.fail(Problem::Malformed)),
    };
    let mut seen = Visibility::Public;
    if dialect.extended() && !line.at_text() {
        seen = visibility(line.word()?).ok_or(line.fail(Problem::Malformed))?;
    }
    let name = line.text()?.into_boxed_str();
    let default = read_typed(&mut line, dialect)?;
    line.finish()?;
    reserve(&mut symbols.variables, line.number())?;
    symbols.variables.push(Variable {
        id,
        name,
        default,
        access,
        scope,
        visibility: seen,
    });
    Ok(())
}

/// A named, typed port record: `<id> "name" <type> <value>`.
fn port(mut line: Line<'_>, dialect: Dialect) -> Result<Port, FormatError> {
    let id = identity(&mut line)?;
    let name = line.text()?.into_boxed_str();
    let default = read_typed(&mut line, dialect)?;
    line.finish()?;
    Ok(Port { id, name, default })
}

fn function(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
    dialect: Dialect,
) -> Result<(), FormatError> {
    let id = identity(&mut head)?;
    let mut function = Function::new(id, GraphId::new(head.assignment("graph=")?));
    while !head.is_done() {
        let word = head.word()?;
        if let Some(owner) = word.strip_prefix("owner=") {
            function.owner = Some(reference(&head, owner)?);
        } else if word == "pure" && dialect.interfaces() {
            function.purity = Purity::Pure;
        } else if let Some(target) = word.strip_prefix("overrides=") {
            function.overrides = Some(reference(&head, target)?);
        } else {
            function.visibility = visibility(word).ok_or(head.fail(Problem::Malformed))?;
        }
        if !dialect.extended() {
            return Err(head.fail(Problem::Malformed));
        }
    }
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
        reserve(ports, line.number())?;
        ports.push(port(line, dialect)?);
    }
}

fn structure(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
    dialect: Dialect,
) -> Result<(), FormatError> {
    let mut structure = Structure {
        id: identity(&mut head)?,
        name: head.text()?.into_boxed_str(),
        fields: Vec::new(),
    };
    head.finish()?;
    loop {
        let mut line = lines.required()?;
        match line.word()? {
            "field" => {
                admit(&line, structure.fields.len(), MAX_PORTS)?;
                reserve(&mut structure.fields, line.number())?;
                structure.fields.push(port(line, dialect)?);
            }
            "end" => {
                line.keyword("struct")?;
                line.finish()?;
                reserve(&mut symbols.structures, line.number())?;
                symbols.structures.push(structure);
                return Ok(());
            }
            _ => return Err(line.fail(Problem::Malformed)),
        }
    }
}

fn enumeration(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
) -> Result<(), FormatError> {
    let mut enumeration = Enumeration {
        id: identity(&mut head)?,
        name: head.text()?.into_boxed_str(),
        next: head.assignment("next=")?,
        cases: Vec::new(),
    };
    head.finish()?;
    loop {
        let mut line = lines.required()?;
        match line.word()? {
            "case" => {
                admit(&line, enumeration.cases.len(), MAX_CASES)?;
                let id = identity(&mut line)?;
                let discriminant = line.parse()?;
                let name = line.text()?.into_boxed_str();
                line.finish()?;
                reserve(&mut enumeration.cases, line.number())?;
                enumeration.cases.push(Case {
                    id,
                    name,
                    discriminant,
                });
            }
            "end" => {
                line.keyword("enum")?;
                line.finish()?;
                reserve(&mut symbols.enumerations, line.number())?;
                symbols.enumerations.push(enumeration);
                return Ok(());
            }
            _ => return Err(line.fail(Problem::Malformed)),
        }
    }
}

fn signal(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
    dialect: Dialect,
) -> Result<(), FormatError> {
    let mut signal = Signal {
        id: identity(&mut head)?,
        name: head.text()?.into_boxed_str(),
        owner: None,
        visibility: Visibility::Public,
        parameters: Vec::new(),
    };
    while !head.is_done() {
        let word = head.word()?;
        match word.strip_prefix("owner=") {
            Some(owner) => signal.owner = Some(reference(&head, owner)?),
            None => signal.visibility = visibility(word).ok_or(head.fail(Problem::Malformed))?,
        }
    }
    loop {
        let mut line = lines.required()?;
        match line.word()? {
            "input" => {
                admit(&line, signal.parameters.len(), MAX_PORTS)?;
                reserve(&mut signal.parameters, line.number())?;
                signal.parameters.push(port(line, dialect)?);
            }
            "end" => {
                line.keyword("signal")?;
                line.finish()?;
                reserve(&mut symbols.signals, line.number())?;
                symbols.signals.push(signal);
                return Ok(());
            }
            _ => return Err(line.fail(Problem::Malformed)),
        }
    }
}

fn class(mut line: Line<'_>, symbols: &mut Symbols) -> Result<(), FormatError> {
    let id = identity(&mut line)?;
    let name = line.text()?.into_boxed_str();
    let base = if line.is_done() {
        None
    } else {
        Some(SymbolId::new(line.assignment("base=")?))
    };
    line.finish()?;
    reserve(&mut symbols.classes, line.number())?;
    symbols.classes.push(Class { id, name, base });
    Ok(())
}

fn import(
    mut line: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
    dialect: Dialect,
) -> Result<(), FormatError> {
    let id = identity(&mut line)?;
    let name = line.text()?.into_boxed_str();
    let of = interfaces::origin(&mut line)?;
    let mut import = Import {
        id,
        name,
        document: of.document,
        symbol: of.symbol,
        lineage: Vec::new(),
        members: Vec::new(),
        withheld: Vec::new(),
    };
    if !line.is_done() {
        if line.word()? != "taken" || !dialect.interfaces() {
            return Err(line.fail(Problem::Malformed));
        }
        line.finish()?;
        interfaces::interface(&mut import, lines, dialect)?;
    }
    reserve(&mut symbols.imports, line.number())?;
    symbols.imports.push(import);
    Ok(())
}

fn tunnel(mut line: Line<'_>, dialect: Dialect) -> Result<Tunnel, FormatError> {
    let id = identity(&mut line)?;
    let name = line.text()?.into_boxed_str();
    let mut ahead = line.clone();
    let carries = if ahead.word()? == "exec" {
        line = ahead;
        Carries::Execution
    } else {
        Carries::Data(read_typed(&mut line, dialect)?)
    };
    line.finish()?;
    Ok(Tunnel { id, name, carries })
}

fn expansion(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
    dialect: Dialect,
) -> Result<(), FormatError> {
    let mut item = Macro {
        id: identity(&mut head)?,
        graph: GraphId::new(head.assignment("graph=")?),
        parent: None,
        inputs: Vec::new(),
        outputs: Vec::new(),
    };
    if !head.is_done() {
        item.parent = Some(GraphId::new(head.assignment("parent=")?));
    }
    head.finish()?;
    loop {
        let mut line = lines.required()?;
        let tunnels = match line.word()? {
            "input" if item.outputs.is_empty() => &mut item.inputs,
            "output" => &mut item.outputs,
            "end" => {
                line.keyword("macro")?;
                line.finish()?;
                reserve(&mut symbols.macros, line.number())?;
                symbols.macros.push(item);
                return Ok(());
            }
            _ => return Err(line.fail(Problem::Malformed)),
        };
        admit(&line, tunnels.len(), MAX_PORTS)?;
        reserve(tunnels, line.number())?;
        tunnels.push(tunnel(line, dialect)?);
    }
}
