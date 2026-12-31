//! The pure functions of the documents that the tables of the rules name: the
//! `Calculation` of a row of `Change` gives the amount it changes, and the
//! `Execution` of a row of `Effect` writes attributes each time the effect
//! executes. The name of each input says what it reads.

use crate::input::Input;
use crate::ir::{Function, Program, Qual, Stmt, Term, Variant};
use crate::origin::{Origin, SiteId};
use crate::refusal::{Gathered, Reason, Refusal};
use crate::relations;
use std::collections::BTreeSet;
use visual::semantic::calculation::{PortRows, Unfit, calculation};
pub(crate) use visual::semantic::calculation::{Read, Write};
pub(crate) use visual::semantic::relations::CalculationRole as Role;
use visual::semantic::relations::Target;
use visual::semantic::{RowKind, Symbols};

const WRONG: &str = "A Calculation or an Execution is the name of a function, written as text.";
const NUMBERS: &str = "The inputs and outputs of a Calculation or an Execution are numbers.";
const ONE: &str = "The function of a Calculation gives one number.";
const WRITES: &str = "The function of an Execution has outputs, each named like an attribute, \
    which it adds to that attribute, or Apply_ followed by one effect, with _ for each dot, \
    which it applies when the output is not 0.";
const READS: &str = "An input of a Calculation or an Execution is named Level, Stacks \
    (in an Execution only), Source_ or Target_ followed by an attribute, SourceCell_ or \
    TargetCell_ followed by Table__Row__column, or Caller_ followed by one tag, with _ for \
    each dot. An Execution also takes SourceTag_ or TargetTag_ followed by one tag, Roll, \
    and Roll_ followed by a word.";
const CELL: &str = "A SourceCell_ or TargetCell_ input of a Calculation or an Execution reads a \
    table cell that is not there, that two tables have, or that names no attribute.";
const REACH: &str = "The function of a Calculation or an Execution runs inside the gameplay \
    world: it reaches no object and waits for nothing.";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Calculation {
    pub name: String,
    pub role: Role,
    pub function: Qual,
    pub reads: Vec<Read>,
    /// What the outputs of an execution do.
    pub writes: Vec<Write>,
}

/// The functions the rows of a document name, each once for each use.
pub(crate) fn named(symbols: &Symbols) -> Result<BTreeSet<(Role, &str)>, &'static str> {
    let several = "A document holds one table of each kind of GAS row.";
    let functions = |to| matches!(to, Target::Function(_));
    let found = relations::named(symbols, functions, (several, WRONG))?;
    let found = found.into_iter().filter_map(|(to, name)| match to {
        Target::Function(role) => Some((role, name)),
        _ => None,
    });
    Ok(found.collect())
}

/// What a build says of a name that names no function it can use.
fn unknown() -> &'static str {
    relations::lacks("Change", "Calculation")
}

/// Every function the tables name, with what each of its inputs reads.
pub(crate) fn resolve(
    input: &Input<'_>,
    program: &Program,
    found: &mut Gathered,
) -> Result<Vec<Calculation>, Refusal> {
    let rows = crate::ability_names::rows(input);
    let names = |kind| crate::ability_names::names(&rows, kind).collect::<Vec<_>>();
    let (attributes, tags) = (names(RowKind::Attribute), names(RowKind::Tag));
    let effects = names(RowKind::Effect);
    let documents: Vec<_> = input
        .documents()
        .map(|document| document.symbols())
        .collect();
    let ports = PortRows {
        attributes: &attributes,
        tags: &tags,
        effects: &effects,
        documents: &documents,
    };
    let functions: Vec<_> = input
        .documents()
        .flat_map(|document| {
            let functions = document.symbols().functions.iter();
            functions.filter_map(move |held| Some((document.name(held.graph)?, held)))
        })
        .collect();
    let mut resolved: Vec<Calculation> = Vec::new();
    let mut checked: Vec<Qual> = Vec::new();
    for document in input.documents() {
        // A table that cannot be read is refused where the content is written.
        let Ok(names) = named(document.symbols()) else {
            continue;
        };
        for (role, name) in names {
            if resolved
                .iter()
                .any(|held| held.role == role && held.name == name)
            {
                continue;
            }
            let mut held = program.functions.iter().filter(|function| {
                function.variant == Variant::Plain
                    && function.owner.is_none()
                    && function.from.is_none()
                    && function.name == name
            });
            let (Some(function), None) = (held.next(), held.next()) else {
                let origin = Origin::glue(document.id(), "game content");
                found.add(Refusal::at(Reason::GameContent(unknown()), origin));
                continue;
            };
            match calculation(functions.iter().copied(), (name, role), ports) {
                Ok(signature) => resolved.push(Calculation {
                    name: function.name.clone(),
                    role,
                    function: function.id,
                    reads: signature.reads,
                    writes: signature.writes,
                }),
                Err(unfit) => refuse(program, found, said(unfit), function.site),
            }
            if !checked.contains(&function.id) {
                checked.push(function.id);
                reaches(program, function, found);
            }
        }
    }
    Ok(resolved)
}

/// What a build says of a function that is not fit to be a calculation.
fn said(unfit: Unfit) -> &'static str {
    match unfit {
        Unfit::Unknown => unknown(),
        Unfit::Numbers => NUMBERS,
        Unfit::One => ONE,
        Unfit::Writes => WRITES,
        Unfit::Reads => READS,
        Unfit::Cell => CELL,
    }
}

fn refuse(program: &Program, found: &mut Gathered, why: &'static str, site: SiteId) {
    let origin = program.sites.get(site);
    found.add(Refusal::new(Reason::GameContent(why)).found_at(origin));
}

/// Refuse what the function, or a function it calls, may not do inside the world.
fn reaches(program: &Program, function: &Function, found: &mut Gathered) {
    let mut reached: Vec<&Function> = Vec::from([function]);
    let mut at = 0;
    while let Some(function) = reached.get(at).copied() {
        for block in &function.blocks {
            for stmt in &block.stmts {
                if !crate::ability_rules::admitted(program, stmt, None)
                    || matches!(
                        stmt,
                        Stmt::Serve {
                            what: crate::aid::Aid::Ability(_),
                            ..
                        }
                    )
                {
                    refuse(program, found, REACH, stmt.site());
                }
            }
            if let Term::Wait { site, .. } = &block.term {
                refuse(program, found, REACH, *site);
            }
        }
        crate::ability_rules::call_on(program, function, &mut reached);
        at += 1;
    }
}
