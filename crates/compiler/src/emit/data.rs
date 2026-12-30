//! `crate::data`: the structures, enumerations and tables of the documents by
//! the names their author gave them, for the handwritten Rust of a game. It is
//! generated from the declarations, so nothing of them is written twice.

use super::names::Names;
use super::ty;
use super::words::{HIDDEN, apart, raw, snake};
use super::writer::Writer;
use crate::ir::{Declared, Program};
use crate::limits::OUTPUT;
use crate::native::ENGINE;
use std::collections::BTreeSet;

/// How many rows one function makes: a function that made thousands would
/// need room on the stack for all of them.
const TOGETHER: usize = 32;

/// The text of the module, or why a declaration cannot be in it.
pub(super) fn write(program: &Program) -> Result<String, String> {
    if let Some(why) = &program.unreadable {
        return Err(why.clone());
    }
    let names = Names::authored(program);
    let mut w = Writer::new(0, OUTPUT);
    let mut types = BTreeSet::new();
    let ours = program.enumerations.iter();
    for item in ours.filter(|held| held.id.document != ENGINE) {
        let owner = ["enumeration '", &item.name, "'"].concat();
        let kind = names.enumeration(item.id);
        admit(&mut types, kind.clone(), (&owner, "two types"))?;
        w.block("#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]");
        w.open(&["pub enum ", &kind, " {"].concat());
        let mut cases = BTreeSet::new();
        for case in &item.cases {
            let named = ["case '", &case.name, "' of ", &owner].concat();
            let name = names.case(item.id, case.id);
            admit(&mut cases, name.clone(), (&named, "two cases"))?;
            w.line(&[&name, " = ", &case.discriminant.to_string(), ","].concat());
        }
        w.close("}");
        w.line("");
    }
    for item in &program.structures {
        let owner = ["structure '", &item.name, "'"].concat();
        let kind = names.structure(item.id);
        admit(&mut types, kind.clone(), (&owner, "two types"))?;
        w.block("#[derive(Clone, Debug, PartialEq)]");
        w.open(&["pub struct ", &kind, " {"].concat());
        let mut fields = BTreeSet::new();
        for field in &item.fields {
            let named = ["field '", &field.name, "' of ", &owner].concat();
            let name = names.field(item.id, field.id);
            admit(&mut fields, name.clone(), (&named, "two fields"))?;
            let of = ty::declared(&names, &field.ty);
            w.line(&["pub ", &name, ": ", &of, ","].concat());
        }
        w.close("}");
        w.line("");
    }
    let mut modules = BTreeSet::new();
    for table in &program.declared {
        let owner = ["table '", &table.name, "'"].concat();
        let module = apart(snake(&table.name), &HIDDEN);
        admit(&mut modules, module.clone(), (&owner, "two tables"))?;
        rows(&mut w, &names, (&raw(module), table));
    }
    w.head("The data of the documents, by the names their author gave.");
    w.check().map_err(|refusal| refusal.to_string())?;
    Ok(w.text)
}

/// Keep `name` among `taken`, unless it is there.
fn admit(
    taken: &mut BTreeSet<String>,
    name: String,
    (owner, twice): (&str, &str),
) -> Result<(), String> {
    if taken.contains(&name) {
        return Err([owner, ": ", twice, " would be called ", &name].concat());
    }
    taken.insert(name);
    Ok(())
}

fn rows(w: &mut Writer, names: &Names<'_>, (module, table): (&str, &Declared)) {
    let of = names.structure_path(table.of);
    let quoted: Vec<String> = table.rows.iter().map(|row| ty::quoted(&row.0)).collect();
    w.open(&["pub mod ", module, " {"].concat());
    w.open("pub fn names() -> &'static [&'static str] {");
    w.line(&["&[", &quoted.join(", "), "]"].concat());
    w.close("}");
    w.line("");
    let parts = 0..table.rows.len().div_ceil(TOGETHER);
    let parts: Vec<String> = parts
        .map(|at| ["part_", &at.to_string()].concat())
        .collect();
    w.open(&["pub fn row(name: &str) -> Option<", &of, "> {"].concat());
    let kind = ["&[fn(&str) -> Option<", &of, ">]"].concat();
    w.line(&["const PARTS: ", &kind, " = &[", &parts.join(", "), "];"].concat());
    w.line("PARTS.iter().find_map(|part| part(name))");
    w.close("}");
    for (part, held) in parts.iter().zip(table.rows.chunks(TOGETHER)) {
        w.line("");
        w.open(&["fn ", part, "(name: &str) -> Option<", &of, "> {"].concat());
        w.open("Some(match name {");
        for (name, value) in held {
            let value = ty::constant(names, value);
            w.line(&[&ty::quoted(name), " => ", &value, ","].concat());
        }
        w.line("_ => return None,");
        w.close("})");
        w.close("}");
    }
    w.close("}");
    w.line("");
}
