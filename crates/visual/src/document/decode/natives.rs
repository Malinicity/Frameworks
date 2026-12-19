//! What a document has taken of the engine.

use super::super::values::read_typed;
use super::super::{Dialect, FormatError, Problem};
use super::interfaces::ports;
use super::lines::{Line, Lines};
use super::{admit, reserve};
use crate::graph::SymbolId;
use crate::semantic::{
    Access, Holding, Index, MAX_SYMBOLS, Native, NativeMember, NativeSort, Passing, Purity,
    Receiver, Requirement, Route, Shape, Symbols,
};

pub(super) fn native(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
    dialect: Dialect,
) -> Result<(), FormatError> {
    let malformed = head.fail(Problem::Malformed);
    let id = SymbolId::new(head.parse()?);
    let sort = head.word()?;
    let mut holding = Holding::Identity;
    if !head.at_text() {
        head.keyword("counted")?;
        holding = Holding::Counted;
    }
    let name = head.text()?.into_boxed_str();
    let sort = match sort {
        "class" => NativeSort::Class,
        "singleton" => NativeSort::Singleton,
        "builtin" => NativeSort::Builtin,
        "utility" => NativeSort::Utility,
        "script" => NativeSort::Script {
            uid: head.text()?.into_boxed_str(),
            path: head.text()?.into_boxed_str(),
            engine: head.text()?.into_boxed_str(),
        },
        _ => return Err(malformed),
    };
    head.finish()?;
    let mut native = Native {
        id,
        name,
        sort,
        holding,
        lineage: Vec::new(),
        required: Vec::new(),
        members: Vec::new(),
    };
    loop {
        let mut line = lines.required()?;
        match line.word()? {
            "ancestor" if native.members.is_empty() => {
                admit(&line, native.lineage.len(), MAX_SYMBOLS)?;
                reserve(&mut native.lineage, line.number())?;
                native.lineage.push(line.text()?.into_boxed_str());
                line.finish()?;
            }
            "requires" if native.members.is_empty() => {
                admit(&line, native.required.len(), MAX_SYMBOLS)?;
                reserve(&mut native.required, line.number())?;
                let constant = !line.at_text();
                if constant {
                    line.keyword("readonly")?;
                }
                let name = line.text()?.into_boxed_str();
                native.required.push(Requirement { name, constant });
                line.finish()?;
            }
            word @ ("variable" | "function" | "signal" | "constant") => {
                admit(&line, native.members.len(), MAX_SYMBOLS)?;
                reserve(&mut native.members, line.number())?;
                let member = member(word, line, lines, dialect)?;
                native.members.push(member);
            }
            "end" => {
                line.keyword("native")?;
                line.finish()?;
                reserve(&mut symbols.natives, line.number())?;
                symbols.natives.push(native);
                return Ok(());
            }
            _ => return Err(line.fail(Problem::Malformed)),
        }
    }
}

/// The words between the revision of a member and its name.
#[derive(Default)]
struct Said {
    access: Access,
    purity: Purity,
    receiver: Receiver,
    overridable: bool,
    dynamic: bool,
    stated: bool,
    passing: Passing,
    index: Option<Index>,
}

fn said(head: &mut Line<'_>) -> Result<Said, FormatError> {
    let mut said = Said::default();
    while !head.at_text() {
        let word = head.word()?;
        let malformed = head.fail(Problem::Malformed);
        match word {
            "mutable" => said.access = Access::ReadWrite,
            "readonly" => said.access = Access::ReadOnly,
            "pure" => said.purity = Purity::Pure,
            "static" => said.receiver = Receiver::Static,
            "virtual" => said.overridable = true,
            "dynamic" => said.dynamic = true,
            "stated" => said.stated = true,
            other => {
                if let Some(value) = other.strip_prefix("index=") {
                    said.index = Some(Index {
                        value: value.parse().map_err(|_| malformed)?,
                        passing: Passing::Natural,
                    });
                    continue;
                }
                let passing = Passing::of_word(other).ok_or(malformed)?;
                match &mut said.index {
                    Some(index) => index.passing = passing,
                    None => said.passing = passing,
                }
            }
        }
    }
    Ok(said)
}

fn member(
    word: &str,
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    dialect: Dialect,
) -> Result<NativeMember, FormatError> {
    let id = SymbolId::new(head.parse()?);
    let revision = head.assignment("revision=")?;
    let said = said(&mut head)?;
    let name = head.text()?.into_boxed_str();
    let (route, shape) = match word {
        "constant" => (
            Route::Name,
            Shape::Constant(read_typed(&mut head, dialect)?),
        ),
        "variable" => (
            Route::Property {
                getter: head.text()?.into_boxed_str(),
                setter: head.text()?.into_boxed_str(),
                index: said.index,
                passing: said.passing,
            },
            Shape::Variable {
                default: read_typed(&mut head, dialect)?,
                access: said.access,
            },
        ),
        "function" => (
            if said.stated {
                Route::Stated
            } else {
                Route::Method {
                    receiver: said.receiver,
                    overridable: said.overridable,
                    dynamic: said.dynamic,
                }
            },
            Shape::Function {
                purity: said.purity,
                inputs: Vec::new(),
                outputs: Vec::new(),
            },
        ),
        _ => (
            Route::Name,
            Shape::Signal {
                parameters: Vec::new(),
            },
        ),
    };
    head.finish()?;
    let mut member = NativeMember {
        id,
        name,
        revision,
        route,
        shape,
    };
    ports(word, &mut member.shape, lines, dialect)?;
    Ok(member)
}
