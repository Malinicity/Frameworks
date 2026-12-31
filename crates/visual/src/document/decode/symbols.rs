//! Declaration records.

use super::super::names::canonical;
use super::super::values::read_typed;
use super::super::{Dialect, FormatError, Problem};
use super::lines::{Line, Lines};
use super::{
    admit, classes, contents, dialogue, interfaces, natives, query, reserve, screens, state_tree,
};
use crate::document::GraphId;
use crate::graph::SymbolId;
use crate::semantic::{
    Access, Carries, Case, Dispatch, Enumeration, Function, Import, MAX_CASES, MAX_DOMAIN,
    MAX_FIELDS, MAX_PARAMETERS, MAX_PORTS, MAX_SYMBOLS, Macro, Port, Purity, Receiver, RowLink,
    Scope, Signal, Source, Structure, Symbols, Tunnel, Variable, Visibility,
};

const VERSION: &str = "version=";

pub(super) fn counter(lines: &mut Lines<'_>) -> Result<u32, FormatError> {
    let mut line = lines.required()?;
    line.keyword("symbols")?;
    let next = line.assignment("next=")?;
    line.finish()?;
    Ok(next)
}

pub(super) fn identity(line: &mut Line<'_>) -> Result<SymbolId, FormatError> {
    Ok(SymbolId::new(line.parse()?))
}

pub(super) fn reference(line: &Line<'_>, digits: &str) -> Result<SymbolId, FormatError> {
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
        "enum" if dialect.extended() => enumeration(head, lines, symbols, dialect),
        "signal" if dialect.extended() => signal(head, lines, symbols, dialect),
        "class" if dialect.extended() => classes::class(head, symbols, dialect),
        "implements" if dialect.engine() => classes::implements(head, symbols),
        "start" if dialect.engine() => classes::start(head, symbols, dialect),
        "import" if dialect.extended() => import(head, lines, symbols, dialect),
        "macro" if dialect.extended() => expansion(head, lines, symbols, dialect),
        "table" if dialect.engine() => contents::table(head, lines, symbols, dialect),
        "timeline" if dialect.engine() => contents::timeline(head, lines, symbols),
        "dialogue" if dialect.engine() => dialogue::dialogue(head, lines, symbols),
        "statetree" if dialect.states() => state_tree::state_tree(head, lines, symbols, dialect),
        "query" if dialect.states() => query::query(head, lines, symbols, dialect.binds()),
        "widget" if dialect.screens() => screens::widget(head, lines, symbols),
        "animation" if dialect.screens() => screens::animation(head, lines, symbols),
        "native" if dialect.engine() => natives::native(head, lines, symbols, dialect),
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
        export: None,
        deprecated: None,
    });
    Ok(())
}

/// A named, typed port record: `<id> "name" <type> <value>`.
fn port(line: Line<'_>, dialect: Dialect) -> Result<Port, FormatError> {
    port_in(line, dialect, &mut Source::Here)
}

/// The same, as a part of something declared by `source`.
fn port_in(mut line: Line<'_>, dialect: Dialect, source: &mut Source) -> Result<Port, FormatError> {
    let id = identity(&mut line)?;
    let name = line.text()?.into_boxed_str();
    let default = read_typed(&mut line, dialect)?;
    part(&mut line, source)?;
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
        } else if word == "waits" && dialect.engine() {
            function.purity = Purity::Waits;
        } else if word == "static" && dialect.engine() {
            function.receiver = Receiver::Static;
        } else if word == "scripted" && dialect.engine() {
            function.dispatch = Dispatch::Scripts;
        } else if let Some(caller) = word.strip_prefix(super::remote::REMOTE)
            && dialect.engine()
        {
            function.remote = Some(super::remote::read(caller, &mut head)?);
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
        // Admission narrows the side of a function that a class declares.
        admit(&line, ports.len(), MAX_PARAMETERS)?;
        reserve(ports, line.number())?;
        ports.push(port(line, dialect)?);
    }
}

/// The rest of a head: nothing, or where another document declares it.
fn source(head: &mut Line<'_>, dialect: Dialect) -> Result<Source, FormatError> {
    if head.is_done() || !dialect.engine() {
        return Ok(Source::Here);
    }
    Ok(Source::Elsewhere {
        origin: interfaces::origin(head)?,
        parts: Vec::new(),
    })
}

/// The identity a part has where another document declares it.
fn part(line: &mut Line<'_>, source: &mut Source) -> Result<(), FormatError> {
    if let Source::Elsewhere { parts, .. } = source {
        let id = SymbolId::new(line.assignment("origin=")?);
        reserve(parts, line.number())?;
        parts.push(id);
    }
    Ok(())
}

/// The version of a structure, stated once its fields have changed. It is read
/// under any schema: earlier builds wrote it under older ones too.
fn version(head: &mut Line<'_>) -> Result<u32, FormatError> {
    let mut ahead = head.clone();
    if head.is_done() || !ahead.word()?.starts_with(VERSION) {
        return Ok(1);
    }
    let version = head.assignment(VERSION)?;
    if version > 1 {
        Ok(version)
    } else {
        Err(head.fail(Problem::Malformed))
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
        version: version(&mut head)?,
        fields: Vec::new(),
        row_links: Vec::new(),
        source: source(&mut head, dialect)?,
    };
    head.finish()?;
    loop {
        let mut line = lines.required()?;
        match line.word()? {
            "field" => {
                admit(&line, structure.fields.len(), MAX_FIELDS)?;
                reserve(&mut structure.fields, line.number())?;
                let field = port_in(line, dialect, &mut structure.source)?;
                structure.fields.push(field);
            }
            "rows" if dialect.links_rows() => {
                admit(&line, structure.row_links.len(), MAX_FIELDS)?;
                reserve(&mut structure.row_links, line.number())?;
                let field = identity(&mut line)?;
                let of = identity(&mut line)?;
                line.finish()?;
                structure.row_links.push(RowLink { field, of });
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
    dialect: Dialect,
) -> Result<(), FormatError> {
    let mut enumeration = Enumeration {
        id: identity(&mut head)?,
        name: head.text()?.into_boxed_str(),
        next: head.assignment("next=")?,
        source: Source::Here,
        cases: Vec::new(),
    };
    let mut most = MAX_CASES;
    let mut ahead = head.clone();
    if dialect.engine() && !head.is_done() && ahead.word()? == "native" {
        head = ahead;
        enumeration.source = Source::Engine;
        most = MAX_DOMAIN;
    } else {
        enumeration.source = source(&mut head, dialect)?;
    }
    head.finish()?;
    loop {
        let mut line = lines.required()?;
        match line.word()? {
            "case" => {
                admit(&line, enumeration.cases.len(), most)?;
                let id = identity(&mut line)?;
                let discriminant = line.parse()?;
                let name = line.text()?.into_boxed_str();
                part(&mut line, &mut enumeration.source)?;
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

fn import(
    mut line: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
    dialect: Dialect,
) -> Result<(), FormatError> {
    let id = identity(&mut line)?;
    let name = line.text()?.into_boxed_str();
    let (document, symbol) = interfaces::of(&mut line, dialect)?;
    let mut import = Import::of(id, name, document, symbol);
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

fn tunnel(
    mut line: Line<'_>,
    dialect: Dialect,
    source: &mut Source,
) -> Result<Tunnel, FormatError> {
    let id = identity(&mut line)?;
    let name = line.text()?.into_boxed_str();
    let mut ahead = line.clone();
    let carries = if ahead.word()? == "exec" {
        line = ahead;
        Carries::Execution
    } else {
        Carries::Data(read_typed(&mut line, dialect)?)
    };
    part(&mut line, source)?;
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
        source: Source::Here,
    };
    let mut ahead = head.clone();
    if !head.is_done() && ahead.word()?.starts_with("parent=") {
        item.parent = Some(GraphId::new(head.assignment("parent=")?));
    }
    item.source = source(&mut head, dialect)?;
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
        tunnels.push(tunnel(line, dialect, &mut item.source)?);
    }
}
