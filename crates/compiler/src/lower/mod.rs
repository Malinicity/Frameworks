//! From documents to the typed program.

mod classes;
mod consts;
mod control;
mod demand;
mod doc;
mod frames;
mod function;
mod lazy;
mod number;
mod object;
mod shared;
mod split;

use crate::input::Input;
use crate::ir::{Case, Enumeration, Field, Program, Structure};
use crate::limits::Budget;
use crate::origin::Origin;
use crate::refusal::{Reason, Refusal, Unsupported};
use doc::Doc;
use function::{Builder, Start};
use visual::graph::Kind;

/// Every declaration and function body of the closure, lowered.
pub(crate) fn program(input: &Input<'_>) -> Result<Program, Refusal> {
    program_within(input, &mut Budget::default())
}

/// The same within bounds of the caller's choosing.
pub(crate) fn program_within(input: &Input<'_>, budget: &mut Budget) -> Result<Program, Refusal> {
    let mut program = Program::default();
    for authoring in input.documents() {
        let doc = Doc::new(authoring);
        program.documents.push(doc.key);
        let symbols = doc.symbols();
        for declared in &symbols.structures {
            let site = program
                .sites
                .intern(Origin::declaration(authoring.id(), declared.id));
            let fields = declared.fields.iter().map(|port| Field {
                id: port.id,
                name: String::from(&*port.name),
                ty: doc.ty(port.ty()),
            });
            program.structures.push(Structure {
                id: doc.qual(declared.id),
                name: String::from(&*declared.name),
                fields: fields.collect(),
                site,
            });
        }
        for declared in &symbols.enumerations {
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
                return Err(Refusal::at(
                    Reason::Unsupported(Unsupported::FreeGraph),
                    origin,
                ));
            }
        }
        for declared in &symbols.classes {
            let class = classes::lower(&doc, declared, &mut program.sites)?;
            program.classes.push(class);
        }
        for declared in &symbols.functions {
            if declared.overrides.is_some() {
                let origin = Origin::declaration(authoring.id(), declared.id);
                let why = Reason::Unsupported(Unsupported::Inheritance);
                return Err(Refusal::at(why, origin));
            }
            let builder = Builder::new(
                doc,
                &mut program.sites,
                budget,
                &mut program.warnings,
                declared,
            );
            program.functions.extend(builder.function(Start::Entry)?);
            let graph = doc.graph(declared.graph)?;
            let roots = graph
                .nodes()
                .filter(|node| matches!(node.kind(), Kind::Handler(_)));
            for (index, node) in roots.enumerate() {
                let builder = Builder::new(
                    doc,
                    &mut program.sites,
                    budget,
                    &mut program.warnings,
                    declared,
                );
                let start = Start::Handler(node.id(), crate::origin::number(index));
                program.functions.extend(builder.function(start)?);
            }
        }
    }
    Ok(program)
}
