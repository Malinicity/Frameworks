//! `crate::data`: the structures, enumerations and tables of the documents by
//! the names their author gave them, for the handwritten Rust of a game. It is
//! generated from the declarations, so nothing of them is written twice.

use super::names::Names;
use super::words::{HIDDEN, ROWS, apart, raw, snake, variant};
use super::writer::Writer;
use super::{linked, ty};
use crate::ir::{Declared, Program};
use crate::limits::OUTPUT;
use crate::links;
use crate::native::ENGINE;
use std::collections::BTreeSet;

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
            // A field that names rows is typed by the variants of their table.
            let of = match field.rows {
                None => ty::declared(&names, &field.ty),
                Some(rows) => {
                    let table = links::target(program, rows);
                    let table = table.map_err(|why| [&named, ": ", why].concat())?;
                    linked::ty(&field.ty, table)
                }
            };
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
        let variants = variants(&owner, table)?;
        rows(&mut w, &names, (&raw(module), table), &variants);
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

/// The variant of each row of `table`, which no two rows share.
fn variants(owner: &str, table: &Declared) -> Result<Vec<String>, String> {
    let mut taken = BTreeSet::new();
    let mut variants = Vec::with_capacity(table.rows.len());
    for (name, _) in &table.rows {
        let variant = variant(name);
        let named = ["row '", name, "' of ", owner].concat();
        admit(&mut taken, variant.clone(), (&named, "two rows"))?;
        variants.push(variant);
    }
    Ok(variants)
}

/// A table as a module: its rows are named by the variants of `Row`, and each is
/// built the first time it is read and lent from then on.
fn rows(
    w: &mut Writer,
    names: &Names<'_>,
    (module, table): (&str, &Declared),
    variants: &[String],
) {
    let of = names.structure_path(table.of);
    let lent = ["&'static ", &of].concat();
    let quoted: Vec<String> = table.rows.iter().map(|row| ty::quoted(&row.0)).collect();
    let paths: Vec<String> = variants
        .iter()
        .map(|name| ["Self::", name].concat())
        .collect();
    w.open(&["pub mod ", module, " {"].concat());
    w.block("#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]");
    w.open("pub enum Row {");
    for variant in variants {
        w.line(&[variant, ","].concat());
    }
    w.close("}");
    w.line("");
    w.open("impl Row {");
    let count = variants.len().to_string();
    let list = paths.join(", ");
    w.line(
        &[
            "pub const ",
            ROWS,
            ": [Self; ",
            &count,
            "] = [",
            &list,
            "];",
        ]
        .concat(),
    );
    w.line("");
    w.open("pub fn name(self) -> &'static str {");
    w.open("match self {");
    for (path, name) in paths.iter().zip(&quoted) {
        w.line(&[path, " => ", name, ","].concat());
    }
    w.close("}");
    w.close("}");
    w.line("");
    w.open("pub fn from_name(name: &str) -> Option<Self> {");
    w.open("match name {");
    for (path, name) in paths.iter().zip(&quoted) {
        w.line(&[name, " => Some(", path, "),"].concat());
    }
    w.line("_ => None,");
    w.close("}");
    w.close("}");
    w.line("");
    w.open(&["pub fn get(self) -> ", &lent, " {"].concat());
    w.open("match self {");
    for (at, path) in paths.iter().enumerate() {
        w.line(&[path, " => row_", &at.to_string(), "(),"].concat());
    }
    w.close("}");
    w.close("}");
    w.close("}");
    w.line("");
    w.open("pub fn names() -> &'static [&'static str] {");
    w.line(&["&[", &quoted.join(", "), "]"].concat());
    w.close("}");
    w.line("");
    w.open(&["pub fn row(name: &str) -> Option<", &lent, "> {"].concat());
    w.line("Row::from_name(name).map(Row::get)");
    w.close("}");
    // One function for each row, so that none needs room on the stack for all of them.
    for (at, (_, value)) in table.rows.iter().enumerate() {
        let value = ty::constant(names, value);
        w.line("");
        w.open(&["fn row_", &at.to_string(), "() -> ", &lent, " {"].concat());
        w.open("std::thread_local! {");
        let built = ["Box::leak(Box::new(", &value, "))"].concat();
        w.line(&["static ROW: ", &lent, " = ", &built, ";"].concat());
        w.close("}");
        w.line("ROW.with(|row| *row)");
        w.close("}");
    }
    w.close("}");
    w.line("");
}
