//! From the typed program to Rust source and the map that explains it.

mod ability;
mod ability_nodes;
mod ability_saved;
mod ability_shared;
mod animations;
mod body;
mod calculations;
mod classes;
mod collect;
mod contents;
mod continued;
mod contract;
mod cross;
pub(crate) use cross::crosses;
mod engine;
mod exported;
mod facade;
mod fold;
mod frame;
mod fuse;
mod imports;
mod lend;
mod lent;
mod lifecycle;
mod names;
mod native;
mod number;
mod offered;
mod positions;
mod relied;
mod remote;
mod saves;
mod serve;
mod shown;
mod signals;
mod stmt;
mod stores;
mod surface;
mod timelines;
pub(crate) mod ty;
mod values;
mod widgets;
mod writer;

pub use contract::{BoundaryType, Export};
pub(crate) use offered::offered;
pub use offered::{LeftOut, ParamKind, Tool, ToolParam};
pub use positions::{Position, Resumption};
pub use relied::{Contract, Declared, Kept, Relied, Seen, Sort};
pub(crate) use ty::quoted;

use crate::ir::Program;
use crate::limits::OUTPUT;
use crate::origin::{Map, Origin};
use crate::readable::Instanced;
use crate::refusal::Refusal;
use names::Names;
use writer::Writer;

/// The files every generated crate has.
pub const SOURCES: [&str; 27] = [
    "Cargo.toml",
    "src/classes.rs",
    "src/collections.rs",
    "src/construct.rs",
    "src/contents.rs",
    "src/cross.rs",
    "src/facade.rs",
    "src/functions.rs",
    "src/lib.rs",
    "src/native.rs",
    "src/network.rs",
    "src/numbers.rs",
    "src/ongoing.rs",
    "src/plan.rs",
    "src/refs.rs",
    "src/saves.rs",
    "src/save_files.rs",
    "src/scenes.rs",
    "src/shows.rs",
    "src/space.rs",
    "src/support.rs",
    "src/texts.rs",
    "src/ties.rs",
    "src/timelines.rs",
    "src/trace.rs",
    "src/types.rs",
    "src/waits.rs",
];

const SUPPORT: &str = include_str!("templates/support.rs.tmpl");
const COLLECTIONS: &str = include_str!("templates/collections.rs.tmpl");
const TEXTS: &str = include_str!("templates/texts.rs.tmpl");
const CROSS: &str = include_str!("templates/cross.rs.tmpl");
const NETWORK: &str = include_str!("templates/network.rs.tmpl");
const PLAN: &str = include_str!("templates/plan.rs.tmpl");
const NUMBERS: &str = include_str!("templates/numbers.rs.tmpl");
const ONGOING: &str = include_str!("templates/ongoing.rs.tmpl");
const REFS: &str = include_str!("templates/refs.rs.tmpl");
const CONSTRUCT: &str = include_str!("templates/construct.rs.tmpl");
const SAVES: &str = include_str!("templates/saves.rs.tmpl");
const SAVE_FILES: &str = include_str!("templates/save_files.rs.tmpl");
const SCENES: &str = include_str!("templates/scenes.rs.tmpl");
const SPACE: &str = include_str!("templates/space.rs.tmpl");
const TIMELINES: &str = include_str!("templates/timelines.rs.tmpl");
const TIES: &str = include_str!("templates/ties.rs.tmpl");
const WAITING: &str = include_str!("templates/waits.rs.tmpl");
const TRACE: &str = include_str!("templates/trace.rs.tmpl");
const SHOWS: &str = include_str!("templates/shows.rs.tmpl");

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
    /// Whether it works in the Godot editor and not in the game.
    pub tools: bool,
    /// The files a tool names, to be read where it runs.
    pub loads: Vec<String>,
    /// The functions of a build of tools that can be run, with what each asks for.
    pub offered: Vec<Tool>,
    /// Those that could have been and are not, with why.
    pub left_out: Vec<LeftOut>,
    /// What the author should look at in a program that was accepted.
    pub warnings: Vec<crate::refusal::Warning>,
    /// What the built library registers with the engine.
    pub api: Vec<Export>,
    /// What scenes, resources and scripts can name of that library.
    pub contract: Contract,
    /// The documents of the compilation, the compiled one first.
    pub documents: Vec<u128>,
    /// Every declaration of those documents, by document and number.
    pub declarations: Vec<(u128, u32)>,
    /// The cores the game links, as files beside its sources; none when it links none.
    pub cores: Vec<SourceFile>,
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
        readable: Vec::new(),
        continued: Vec::new(),
        classes: instanced(program),
        owners: owners(program),
    };
    let mut files = vec![
        file("src/support.rs", SUPPORT),
        file("src/collections.rs", COLLECTIONS),
        file("src/texts.rs", TEXTS),
    ];
    // What is left of the bound on everything the writers hand out.
    let mut room = output;
    let whole = Origin::Glue {
        document: first_document(program),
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
        numbered(&mut types, &names, item);
        shown::enumeration(&mut types, &names, item);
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
        shown::structure(&mut types, &names, item);
    }
    saves::write(&mut types, (program, &names))?;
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
    let mut bodies = Vec::new();
    for (number, (item, held)) in program.functions.iter().zip(prepared).enumerate() {
        let before = functions.spans.len();
        body::function(
            &mut functions,
            program,
            &names,
            (number, item),
            held,
            &needs,
        )?;
        bodies.push(before..functions.spans.len());
        let at = program.sites.get(item.site);
        functions.check().map_err(|refusal| refusal.found_at(at))?;
    }
    functions.head("Function bodies of the documents.");
    room = written(&functions, room, &whole)?;
    map.continued = continued::links(program, &names, &functions.spans, &bodies);
    files.push(SourceFile {
        path: String::from("src/functions.rs"),
        text: functions.text,
    });
    map.spans.extend(functions.spans);
    map.readable.extend(functions.readable);
    let class_index = crate::origin::number(files.len());
    let mut classes = Writer::new(class_index, room);
    classes::write(&mut classes, (program, &names, &needs))?;
    ability::write(&mut classes, program, &names)?;
    room = written(&classes, room, &whole)?;
    files.push(SourceFile {
        path: String::from("src/classes.rs"),
        text: classes.text,
    });
    map.spans.extend(classes.spans);
    let mut surface = Writer::new(crate::origin::number(files.len()), room);
    facade::write(&mut surface, (program, &names, &needs))?;
    room = written(&surface, room, &whole)?;
    files.push(SourceFile {
        path: String::from("src/facade.rs"),
        text: surface.text,
    });
    map.spans.extend(surface.spans);
    let mut data = Writer::new(crate::origin::number(files.len()), room);
    contents::write(&mut data, program, &names);
    written(&data, room, &whole)?;
    files.push(SourceFile {
        path: String::from("src/contents.rs"),
        text: data.text,
    });
    map.spans.extend(data.spans);
    files.push(file("src/native.rs", NATIVE));
    files.push(library(program));
    files.push(file("Cargo.toml", MANIFEST));
    // A game plans nothing, and has nothing of the editor that would.
    calculations::add(&mut files, program, &names, &needs)?;
    let plan = if program.tools { PLAN } else { UNPLANNED };
    files.push(file("src/plan.rs", plan));
    if !program.abilities.is_empty() {
        files.push(file("src/abilities.rs", ABILITIES));
        files.push(file("src/ability_acts.rs", ABILITY_ACTS));
        files.push(file("src/ability_record.rs", ABILITY_RECORD));
    }
    files.push(file("src/ties.rs", TIES));
    files.push(file("src/timelines.rs", TIMELINES));
    files.push(file("src/waits.rs", WAITING));
    files.push(file("src/trace.rs", &traced(program)));
    files.push(file("src/shows.rs", SHOWS));
    files.push(file("src/cross.rs", CROSS));
    files.push(file("src/numbers.rs", NUMBERS));
    files.push(file("src/network.rs", NETWORK));
    files.push(file("src/ongoing.rs", ONGOING));
    files.push(file("src/refs.rs", REFS));
    files.push(file("src/saves.rs", SAVES));
    files.push(file("src/save_files.rs", SAVE_FILES));
    files.push(file("src/scenes.rs", SCENES));
    files.push(file("src/construct.rs", CONSTRUCT));
    files.push(file("src/space.rs", SPACE));
    let warnings = program
        .warnings
        .iter()
        .filter_map(|site| program.sites.get(*site).cloned())
        .map(crate::refusal::Warning::may_always_fault)
        .collect();
    Ok(Generated {
        files,
        map,
        tools: program.tools,
        loads: names.files_named(),
        offered: Vec::new(),
        left_out: Vec::new(),
        warnings,
        api: contract::exports(program, &names),
        contract: relied::contract(program, &names),
        documents: program.documents.clone(),
        declarations: declarations(program),
        cores: Vec::new(),
    })
}

/// The classes a Debug build numbers its instances by.
fn instanced(program: &Program) -> Vec<Instanced> {
    let classes = program.classes.iter().map(|class| Instanced {
        document: class.id.document,
        name: class.name.clone(),
    });
    classes.collect()
}

/// The class of each function, in the order a Debug build numbers them.
fn owners(program: &Program) -> Vec<Option<u32>> {
    let owner = |function: &crate::ir::Function| {
        let classes = &program.classes;
        let at = classes
            .iter()
            .position(|class| Some(class.id) == function.owner);
        at.map(crate::origin::number)
    };
    program.functions.iter().map(owner).collect()
}

/// What a Debug build records where execution has been, with a place for
/// each site and function of this program.
fn traced(program: &Program) -> String {
    let sizes = [
        ("pub const SITES: usize = 64;", program.sites.len()),
        ("pub const FUNCTIONS: usize = 16;", program.functions.len()),
    ];
    sizes
        .iter()
        .fold(String::from(TRACE), |text, (line, count)| {
            let name = line.split_once('=').map_or(*line, |(name, _)| name);
            let sized = [name, "= ", &count.to_string(), ";"].concat();
            text.replacen(line, &sized, 1)
        })
}

/// The number of each case, for the enumerations that cross to the engine.
fn numbered(w: &mut Writer, names: &Names<'_>, item: &crate::ir::Enumeration) {
    let name = names.enumeration(item.id);
    w.open(&["impl crate::support::Numbered for ", &name, " {"].concat());
    w.open("fn of(number: i64) -> Option<Self> {");
    w.open("Some(match number {");
    for case in &item.cases {
        let number = case.discriminant.to_string();
        let held = [&number, " => Self::", &names.case(item.id, case.id), ","];
        w.line(&held.concat());
    }
    w.line("_ => return None,");
    w.close("})");
    w.close("}");
    w.line("");
    w.open("fn number(self) -> i64 {");
    w.line("self as i64");
    w.close("}");
    w.close("}");
    w.line("");
}

/// The document the whole program is spoken of by. The game of a project
/// that only has tools is of none.
fn first_document(program: &Program) -> u128 {
    let first = program.documents.first();
    first.map_or(0, |held| *held)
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
const ABILITIES: &str = include_str!("templates/ability.rs.tmpl");
const ABILITY_ACTS: &str = include_str!("templates/ability_acts.rs.tmpl");
const ABILITY_RECORD: &str = include_str!("templates/ability_record.rs.tmpl");
const NATIVE: &str = include_str!("templates/native.rs.tmpl");
const UNPLANNED: &str = "//! A game plans nothing.\n";
const MANIFEST: &str = include_str!("templates/Cargo.toml.tmpl");

/// The root of the crate. A module with nothing to show is not re-exported:
/// the generated crate is built with warnings denied.
fn library(program: &Program) -> SourceFile {
    let types = !program.structures.is_empty() || !program.enumerations.is_empty();
    let exports = [
        (!program.functions.is_empty(), "pub use functions::*;\n"),
        (!program.classes.is_empty(), "pub use classes::*;\n"),
        (true, "pub use support::{Fault, FaultKind, Held, Ref};\n"),
        (types, "pub use types::*;\n"),
    ];
    let shown: String = exports
        .iter()
        .filter_map(|(present, line)| present.then_some(*line))
        .collect();
    // The marker without its line end: a checkout that ends lines with CR LF
    // must not leave the crate without its exports.
    let mut root = LIB.replacen("// @exports", shown.trim_end(), 1);
    if !program.abilities.is_empty() {
        root = root.replacen("mod classes;", "pub mod abilities;\nmod classes;", 1);
    }
    root = calculations::declared(program, root);
    file("src/lib.rs", &root)
}

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile {
        path: String::from(path),
        text: String::from(text),
    }
}
