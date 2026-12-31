//! From documents to the typed program.

mod ability;
mod animations;
mod classes;
mod consts;
mod contents;
mod control;
mod demand;
mod doc;
mod family;
mod flow;
mod frames;
mod function;
mod gather;
mod lazy;
mod natives;
mod number;
mod object;
mod reach;
mod refer;
mod rest;
mod saves;
mod service;
mod shared;
mod signals;
mod split;
mod state;
mod step;
mod values;
mod waiting;
mod widgets;

use crate::input::Input;
use crate::ir::{Case, Enumeration, Field, Library, Program, Qual, Structure};
use crate::limits::{Budget, Whole};
use crate::origin::Origin;
use crate::refusal::{Gathered, Reason, Refusal, Refusals, Unsupported};
use doc::Doc;
use family::Family;
use function::{Builder, Start};
use natives::Natives;
use state::States;
use visual::graph::Kind;
use visual::semantic::{Holding, Purity};

/// The class of the functions of a tool document that names none.
const TOOLS_LIBRARY: &str = "ToolFunctions";

/// Every declaration and function body of the closure, lowered.
pub(crate) fn program(input: &Input<'_>) -> Result<Program, Refusals> {
    program_within(input, &mut Budget::default())
}

/// The same within bounds of the caller's choosing.
pub(crate) fn program_within(input: &Input<'_>, budget: &mut Budget) -> Result<Program, Refusals> {
    let mut found = Gathered::default();
    let mut program = Program {
        tools: input.is_tools(),
        ..Program::default()
    };
    let mut natives = Natives::of(input, &mut program.sites)?;
    program.natives = std::mem::take(&mut natives.classes);
    program.enumerations = std::mem::take(&mut natives.enumerations);
    let family = Family::of(input, |authoring| Doc::new(authoring, &natives))?;
    let mut whole = Whole::of(budget);
    let mut states = States::default();
    for (place, authoring) in input.documents().enumerate() {
        *budget = whole.next();
        let doc = Doc::new(authoring, &natives);
        program.documents.push(doc.key);
        let symbols = doc.symbols();
        // A document compiled for another one shows nothing of its own, and
        // one that has nothing to show needs no class for it unless no other
        // has one to tell the faults.
        let free = symbols.functions.iter().any(|held| held.owner.is_none());
        let only = input.shows(place) && !input.shows(place + 1);
        let last = only && program.libraries.is_empty();
        let shows = last || free || symbols.settings.library.is_some();
        if shows && input.shows(place) {
            let origin = Origin::glue(authoring.id(), "library");
            // The library of the tools is loaded beside the game's: an unnamed one of tools
            // does not take the name an unnamed one of the game has.
            let name = match symbols.settings.library {
                None if input.is_tools() => TOOLS_LIBRARY,
                _ => symbols.settings.library(),
            };
            if input.is_of_engine(name) {
                return Err(engine_class(origin).into());
            }
            program.libraries.push(Library {
                document: doc.key,
                name: String::from(name),
                site: program.sites.intern(origin),
            });
        }
        // What another document declares is written with that document.
        let here = symbols.structures.iter();
        for declared in here.filter(|held| held.source.is_here()) {
            let site = program
                .sites
                .intern(Origin::declaration(authoring.id(), declared.id));
            let fields = declared.fields.iter().map(|port| Field {
                id: port.id,
                name: String::from(&*port.name),
                ty: doc.ty(port.ty()),
                rows: declared.linked(port.id).map(|of| doc.qual(of)),
            });
            program.structures.push(Structure {
                id: doc.qual(declared.id),
                name: String::from(&*declared.name),
                fields: fields.collect(),
                site,
            });
        }
        for declared in symbols
            .enumerations
            .iter()
            .filter(|held| held.source.is_here())
        {
            let site = program
                .sites
                .intern(Origin::declaration(authoring.id(), declared.id));
            let cases = declared.cases.iter().map(|case| Case {
                id: case.id,
                name: String::from(&*case.name),
                discriminant: case.discriminant,
            });
            program.enumerations.push(Enumeration {
                id: doc.qual(declared.id),
                name: String::from(&*declared.name),
                cases: cases.collect(),
                site,
            });
        }
        for (graph, _) in authoring.graphs() {
            let body = symbols.function_of(graph).is_some() || symbols.macro_of(graph).is_some();
            let first = authoring
                .session(graph)
                .and_then(|held| held.graph().nodes().next());
            if let (false, Some(node)) = (body, first) {
                let origin = Origin::node(authoring.id(), graph, node.id(), &[]);
                found.add(Refusal::at(
                    Reason::Unsupported(Unsupported::FreeGraph),
                    origin,
                ));
            }
        }
        for declared in &symbols.classes {
            if input.is_of_engine(&declared.name) {
                found.add(engine_class(Origin::declaration(
                    authoring.id(),
                    declared.id,
                )));
                continue;
            }
            let lowered = classes::lower(&family, (&doc, declared), &mut program.sites);
            let Some(class) = found.keep(lowered)? else {
                continue;
            };
            if let Some(id) = classes::taken(&doc, declared, &class, input) {
                let origin = Origin::declaration(authoring.id(), id);
                let why = Reason::Unsupported(Unsupported::EngineName);
                found.add(Refusal::at(why, origin));
            }
            if declared.ability {
                program.abilities.push(class.id);
            }
            program.classes.push(class);
        }
        for declared in &symbols.functions {
            // An interface has nothing to run.
            if declared
                .owner
                .is_some_and(|owner| symbols.is_interface(owner))
            {
                continue;
            }
            // One for each class that has it, whole like the class is.
            let holding = declared.runs_for().map(|owner| symbols.holding(owner));
            let runs: Vec<Option<(Qual, Holding)>> = match declared.runs_for().zip(holding) {
                Some((owner, holding)) => {
                    let among = family.among(doc.qual(owner)).iter();
                    among.map(|class| Some((*class, holding))).collect()
                }
                None => Vec::from([None]),
            };
            let graph = doc.graph(declared.graph)?;
            for own in runs {
                let roots = graph.nodes();
                let mut handlers = Vec::new();
                for node in roots {
                    match node.kind() {
                        kind @ (Kind::Handler(_) | Kind::Service(..)) if kind.begins() => {
                            handlers.push(Start::Handler(node.id(), 0));
                        }
                        Kind::Timeline(_) => handlers.extend(contents::moments(&doc, node, graph)),
                        _ => {}
                    }
                }
                for (at, start) in handlers.iter_mut().enumerate() {
                    start.count(crate::origin::number(at));
                }
                // What waits is run where it is called, and is nothing by itself.
                let entry = (declared.purity != Purity::Waits).then_some(Start::Entry);
                for start in entry.into_iter().chain(handlers) {
                    let builder = Builder::new(
                        doc,
                        (&family, own),
                        &mut program.sites,
                        budget,
                        &mut program.warnings,
                        &mut states,
                        declared,
                    );
                    let lowered = builder.function(start, &mut found);
                    program
                        .functions
                        .extend(found.keep(lowered)?.into_iter().flatten());
                }
            }
        }
        whole.close(budget, &Origin::glue(authoring.id(), "document"))?;
    }
    found.finish()?;
    states.settle(&mut program.classes);
    for reached in states.reached {
        let function = reach::lower(&family, &mut program.sites, reached)?;
        program.functions.push(function);
    }
    widgets::gather(input, &natives, &family, &mut program, &mut found)?;
    animations::gather(input, &natives, &family, &mut program, &mut found)?;
    found.finish()?;
    saves::gather(input, &natives, &mut program)?;
    contents::gather(input, &natives, &mut program)?;
    contents::declared(input, &natives, &mut program);
    Ok(program)
}

fn engine_class(origin: Origin) -> Refusal {
    Refusal::at(Reason::Unsupported(Unsupported::EngineClass), origin)
}
