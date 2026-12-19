//! How the structures a program keeps in files are written and read.

use super::names::Names;
use super::ty;
use super::writer::Writer;
use crate::ir::{Const, Program, Saved};
use crate::refusal::Refusal;

/// One implementation for each structure that is kept, beside its
/// declaration, and one for each enumeration inside them.
pub(super) fn write(
    w: &mut Writer,
    (program, names): (&Program, &Names<'_>),
) -> Result<(), Refusal> {
    for saved in &program.saved {
        structure(w, (program, names), saved)?;
    }
    if program.saved.is_empty() {
        return Ok(());
    }
    for item in &program.enumerations {
        let name = names.enumeration(item.id);
        w.open(&["impl crate::saves::Saved for ", &name, " {"].concat());
        w.open("fn saved(&self) -> godot::prelude::Variant {");
        w.line("godot::prelude::ToGodot::to_variant(&crate::support::Numbered::number(*self))");
        w.close("}");
        w.line("");
        w.open(READ);
        w.line("crate::saves::read_case(given)");
        w.close("}");
        w.close("}");
        w.line("");
    }
    Ok(())
}

const READ: &str =
    "fn read(given: &godot::prelude::Variant, _: usize) -> Result<Self, crate::saves::Trouble> {";
const READ_WITHIN: &str = "fn read(given: &godot::prelude::Variant, depth: usize) -> Result<Self, crate::saves::Trouble> {";

fn structure(
    w: &mut Writer,
    (program, names): (&Program, &Names<'_>),
    saved: &Saved,
) -> Result<(), Refusal> {
    let gone = Refusal::internal("a saved structure that is gone");
    let item = program.structure(saved.id).ok_or(gone)?;
    let Const::Record(_, starts) = &saved.start else {
        return Err(Refusal::internal(
            "a structure that starts as something else",
        ));
    };
    let name = names.structure(saved.id);
    w.open(&["impl crate::saves::Record for ", &name, " {"].concat());
    let document = saved.id.document.to_string();
    let declaration = saved.id.id.number().to_string();
    let whose = ["\"", &document, "\", \"", &declaration, "\""].concat();
    w.line(&["const WHOSE: [&'static str; 2] = [", &whose, "];"].concat());
    w.line(&["const VERSION: i64 = ", &saved.version.to_string(), ";"].concat());
    w.line("");
    w.open("fn start() -> Self {");
    w.line(&ty::constant(names, &saved.start));
    w.close("}");
    w.close("}");
    w.line("");
    w.open(&["impl crate::saves::Saved for ", &name, " {"].concat());
    w.open("fn saved(&self) -> godot::prelude::Variant {");
    w.open("crate::saves::fields(<Self as crate::saves::Record>::VERSION, &[");
    for field in &item.fields {
        let (id, held) = (
            field.id.number().to_string(),
            names.field(item.id, field.id),
        );
        let line = [
            "(",
            &id,
            ", crate::saves::Saved::saved(&self.",
            &held,
            ")),",
        ];
        w.line(&line.concat());
    }
    w.close("])");
    w.close("}");
    w.line("");
    w.open(READ_WITHIN);
    let version = "<Self as crate::saves::Record>::VERSION";
    let fields = ["crate::saves::Fields::of(given, ", version, ", depth)?;"].concat();
    let bound = if item.fields.is_empty() {
        "let _ = "
    } else {
        "let held = "
    };
    w.line(&[bound, &fields].concat());
    w.open("Ok(Self {");
    for (field, start) in item.fields.iter().zip(starts) {
        let (id, held) = (
            field.id.number().to_string(),
            names.field(item.id, field.id),
        );
        let start = ty::constant(names, start);
        w.line(&[&held, ": held.take(", &id, ", ", &start, ")?,"].concat());
    }
    w.close("})");
    w.close("}");
    w.close("}");
    w.line("");
    Ok(())
}
