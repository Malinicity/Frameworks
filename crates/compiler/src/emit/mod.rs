//! From the typed program to Rust source and the map that explains it.

mod body;
mod classes;
mod facade;
mod fold;
mod fuse;
mod imports;
mod names;
mod number;
mod stmt;
mod stores;
mod surface;
mod ty;
mod writer;

use crate::ir::Program;
use crate::origin::Map;
use crate::refusal::Refusal;
use imports::{Imports, PRELUDE};
use names::Names;
use writer::Writer;

const SUPPORT: &str = include_str!("templates/support.rs.tmpl");
const COLLECTIONS: &str = include_str!("templates/collections.rs.tmpl");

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
}

pub(crate) fn program(program: &Program) -> Result<Generated, Refusal> {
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
    let mut types = Writer::new(files.len() as u32);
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
                &ty::ty(&names, &field.ty),
                ",",
            ];
            types.line(&line.concat());
        }
        types.close("}");
        types.line("");
    }
    let uses = Imports::new(&types.text)
        .name("crate::collections", "OrderedMap")
        .name("crate::collections", "OrderedSet")
        .name("crate::support", "Ref")
        .text();
    types.head("Structures and enumerations of the documents.", &uses);
    files.push(SourceFile {
        path: String::from("src/types.rs"),
        text: types.text,
    });
    map.spans.extend(types.spans);

    let index = files.len() as u32;
    let mut functions = Writer::new(index);
    for item in &program.functions {
        body::function(&mut functions, program, &names, item)?;
    }
    let uses = Imports::new(&functions.text)
        .module("crate::collections")
        .module("crate::support")
        .name("crate::collections", "OrderedMap")
        .name("crate::collections", "OrderedSet")
        .name("crate::support", "Outcome")
        .name("crate::support", "Ref")
        .when("crate::types", "*", classes::types_of(program, &names))
        .when(
            "crate::classes",
            "*",
            program.classes.iter().map(|item| names.class(item.id)),
        )
        .when("godot::prelude", "*", PRELUDE)
        .text();
    functions.head("Function bodies of the documents.", &uses);
    files.push(SourceFile {
        path: String::from("src/functions.rs"),
        text: functions.text,
    });
    map.spans.extend(functions.spans);
    let class_index = crate::origin::number(files.len());
    let mut classes = Writer::new(class_index);
    classes::write(&mut classes, program, &names);
    files.push(SourceFile {
        path: String::from("src/classes.rs"),
        text: classes.text,
    });
    map.spans.extend(classes.spans);
    let mut surface = Writer::new(crate::origin::number(files.len()));
    facade::write(&mut surface, program, &names);
    files.push(SourceFile {
        path: String::from("src/facade.rs"),
        text: surface.text,
    });
    files.push(file("src/native.rs", NATIVE));
    files.push(file("src/lib.rs", LIB));
    files.push(file("Cargo.toml", MANIFEST));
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
    })
}

const LIB: &str = include_str!("templates/lib.rs.tmpl");
const NATIVE: &str = include_str!("templates/native.rs.tmpl");
const MANIFEST: &str = include_str!("templates/Cargo.toml.tmpl");

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile {
        path: String::from(path),
        text: String::from(text),
    }
}

impl Generated {
    /// The origin of what rustc points at: byte `offset` of the generated
    /// file `path`, in either path spelling. `None` when the text there was
    /// not produced by a node (the fixed support code).
    pub fn origin_at(&self, path: &str, offset: u32) -> Option<&crate::origin::Origin> {
        let same = |held: &str| held.replace('\\', "/") == path.replace('\\', "/");
        let file = self.files.iter().position(|item| same(&item.path))?;
        let site = self.map.at(crate::origin::number(file), offset)?;
        self.map.origin(site.number())
    }
}

impl Generated {
    /// Where the text a site produced begins: the generated file and its
    /// 1-based line. The first text of the site wins, so a node that emits
    /// several statements is found at its first one.
    pub fn position_of(&self, site: u32) -> Option<(&str, u32)> {
        let first = self
            .map
            .spans
            .iter()
            .filter(|span| span.site.number() == site)
            .min_by_key(|span| (span.file, span.start))?;
        let file = self.files.get(usize::try_from(first.file).ok()?)?;
        let before = file.text.get(..usize::try_from(first.start).ok()?)?;
        let line = before.bytes().filter(|byte| *byte == b'\n').count();
        Some((&file.path, crate::origin::number(line + 1)))
    }
}
