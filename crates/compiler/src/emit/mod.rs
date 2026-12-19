//! From the typed program to Rust source and the map that explains it.

mod body;
mod classes;
mod contract;
mod facade;
mod fold;
mod frame;
mod fuse;
mod imports;
mod names;
mod number;
mod positions;
mod stmt;
mod stores;
mod surface;
mod ty;
mod values;
mod writer;

pub use contract::{BoundaryType, Export};
pub use positions::Position;

use crate::ir::Program;
use crate::limits::OUTPUT;
use crate::origin::{Map, Origin};
use crate::refusal::Refusal;
use names::Names;
use writer::Writer;

/// The files every generated crate has.
pub const SOURCES: [&str; 10] = [
    "Cargo.toml",
    "src/classes.rs",
    "src/collections.rs",
    "src/facade.rs",
    "src/functions.rs",
    "src/lib.rs",
    "src/native.rs",
    "src/support.rs",
    "src/types.rs",
    "src/waits.rs",
];

const SUPPORT: &str = include_str!("templates/support.rs.tmpl");
const COLLECTIONS: &str = include_str!("templates/collections.rs.tmpl");
const WAITING: &str = include_str!("templates/waits.rs.tmpl");

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceFile {
    /// Path relative to the root of the generated crate.
    pub path: String,
    pub text: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Generated {
    pub files: Vec<SourceFile>,
    pub map: Map,
    /// What the author should look at in a program that was accepted.
    pub warnings: Vec<crate::refusal::Warning>,
    /// What the built library registers with the engine.
    pub api: Vec<Export>,
    /// The documents of the compilation, the compiled one first.
    pub documents: Vec<u128>,
    /// Every declaration of those documents, by document and number.
    pub declarations: Vec<(u128, u32)>,
}

pub(crate) fn program(program: &Program) -> Result<Generated, Refusal> {
    program_within(program, OUTPUT)
}

/// The same, writing at most `output` bytes of source.
pub(crate) fn program_within(program: &Program, output: usize) -> Result<Generated, Refusal> {
    surface::check(program)?;
    let names = Names::new(program);
    let mut map = Map {
        sites: program.sites.clone(),
        spans: Vec::new(),
    };
    let mut files = vec![
        file("src/support.rs", SUPPORT),
        file("src/collections.rs", COLLECTIONS),
    ];
    // What is left of the bound on everything the writers hand out.
    let mut room = output;
    let whole = Origin::Glue {
        document: first_document(program)?,
        why: "generated source",
    };
    let mut types = Writer::new(files.len() as u32, room);
    for item in &program.enumerations {
        types.block("#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]");
        types.open_at(
            item.site,
            &["pub enum ", &names.enumeration(item.id), " {"].concat(),
        );
        for case in &item.cases {
            let line = [
                &names.case(item.id, case.id),
                " = ",
                &case.discriminant.to_string(),
                ",",
            ];
            types.line(&line.concat());
        }
        types.close("}");
        types.line("");
    }
    for item in &program.structures {
        types.block("#[derive(Clone, Debug, PartialEq)]");
        types.open_at(
            item.site,
            &["pub struct ", &names.structure(item.id), " {"].concat(),
        );
        for field in &item.fields {
            let line = [
                "pub ",
                &names.field(item.id, field.id),
                ": ",
                &ty::declared(&names, &field.ty),
                ",",
            ];
            types.line(&line.concat());
        }
        types.close("}");
        types.line("");
    }
    types.head("Structures and enumerations of the documents.");
    room = written(&types, room, &whole)?;
    files.push(SourceFile {
        path: String::from("src/types.rs"),
        text: types.text,
    });
    map.spans.extend(types.spans);

    let index = files.len() as u32;
    let mut functions = Writer::new(index, room);
    let (prepared, needs) = frame::prepare(program, &names)?;
    for (item, held) in program.functions.iter().zip(prepared) {
        body::function(&mut functions, program, &names, item, held, &needs)?;
        let at = program.sites.get(item.site);
        functions.check().map_err(|refusal| refusal.found_at(at))?;
    }
    functions.head("Function bodies of the documents.");
    room = written(&functions, room, &whole)?;
    files.push(SourceFile {
        path: String::from("src/functions.rs"),
        text: functions.text,
    });
    map.spans.extend(functions.spans);
    let class_index = crate::origin::number(files.len());
    let mut classes = Writer::new(class_index, room);
    classes::write(&mut classes, program, &names, &needs)?;
    room = written(&classes, room, &whole)?;
    files.push(SourceFile {
        path: String::from("src/classes.rs"),
        text: classes.text,
    });
    map.spans.extend(classes.spans);
    let mut surface = Writer::new(crate::origin::number(files.len()), room);
    facade::write(&mut surface, program, &names, &needs)?;
    written(&surface, room, &whole)?;
    files.push(SourceFile {
        path: String::from("src/facade.rs"),
        text: surface.text,
    });
    map.spans.extend(surface.spans);
    files.push(file("src/native.rs", NATIVE));
    files.push(library(program));
    files.push(file("Cargo.toml", MANIFEST));
    files.push(file("src/waits.rs", WAITING));
    let warnings = program
        .warnings
        .iter()
        .filter_map(|site| program.sites.get(*site).cloned())
        .map(crate::refusal::Warning::may_always_fault)
        .collect();
    Ok(Generated {
        files,
        map,
        warnings,
        api: contract::exports(program, &names),
        documents: program.documents.clone(),
        declarations: declarations(program),
    })
}

fn first_document(program: &Program) -> Result<u128, Refusal> {
    let first = program.documents.first().copied();
    first.ok_or(Refusal::internal("a program without a document"))
}

/// What is left of the output bound after `writer`, or its refusal.
fn written(writer: &Writer, room: usize, whole: &Origin) -> Result<usize, Refusal> {
    writer
        .check()
        .map_err(|refusal| refusal.found_at(Some(whole)))?;
    Ok(room.saturating_sub(writer.text.len()))
}

fn declarations(program: &Program) -> Vec<(u128, u32)> {
    let functions = program.functions.iter().map(|item| item.id);
    let classes = program.classes.iter().map(|item| item.id);
    let structures = program.structures.iter().map(|item| item.id);
    let enumerations = program.enumerations.iter().map(|item| item.id);
    let all: std::collections::BTreeSet<_> = functions
        .chain(classes)
        .chain(structures)
        .chain(enumerations)
        .map(|held| (held.document, held.id.number()))
        .collect();
    all.into_iter().collect()
}

const LIB: &str = include_str!("templates/lib.rs.tmpl");
const NATIVE: &str = include_str!("templates/native.rs.tmpl");
const MANIFEST: &str = include_str!("templates/Cargo.toml.tmpl");

/// The root of the crate. A module with nothing to show is not re-exported:
/// the generated crate is built with warnings denied.
fn library(program: &Program) -> SourceFile {
    let types = !program.structures.is_empty() || !program.enumerations.is_empty();
    let exports = [
        (!program.functions.is_empty(), "pub use functions::*;\n"),
        (!program.classes.is_empty(), "pub use classes::*;\n"),
        (true, "pub use support::{Fault, FaultKind, Ref};\n"),
        (types, "pub use types::*;\n"),
    ];
    let shown: String = exports
        .iter()
        .filter_map(|(present, line)| present.then_some(*line))
        .collect();
    // The marker without its line end: a checkout that ends lines with CR LF
    // must not leave the crate without its exports.
    file(
        "src/lib.rs",
        &LIB.replacen("// @exports", shown.trim_end(), 1),
    )
}

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile {
        path: String::from(path),
        text: String::from(text),
    }
}
