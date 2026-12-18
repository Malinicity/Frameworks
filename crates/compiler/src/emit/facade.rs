//! The engine-facing surface: one class whose static methods are the
//! functions of the main document.
//!
//! Faults never cross as panics. The boundary tells the engine once and
//! hands back the default of the result type; Rust callers use the typed
//! `Result` API of `functions` instead.
//!
//! Engine types: integers, floats, booleans and text cross as themselves,
//! an enumeration as the number of its case, several results as an array in
//! declaration order. Structures, collections and references have no engine
//! form yet, so a function that takes or returns one stays Rust-only.

use super::names::{Names, ident, local};
use super::writer::Writer;
use crate::ir::{Function, Program, Ty};

pub(super) fn crossing(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Int | Ty::Float | Ty::Bool | Ty::Text | Ty::Enum(_) | Ty::Object(_)
    )
}

pub(super) fn exposed(function: &Function, program: &Program) -> bool {
    let own = program.documents.first().copied() == Some(function.id.document);
    let params = function
        .params
        .iter()
        .all(|id| function.local(*id).is_some_and(|held| crossing(&held.ty)));
    own && function.variant == crate::ir::Variant::Plain
        && function.owner.is_none()
        && params
        && function.results.iter().all(crossing)
}

pub(super) fn engine_ty(ty: &Ty) -> &'static str {
    match ty {
        Ty::Object(_) => "Option<Gd<Node>>",
        Ty::Int | Ty::Enum(_) => "i64",
        Ty::Float => "f32",
        Ty::Bool => "bool",
        _ => "GString",
    }
}

/// The text that turns `value`, as the engine gave it, into the generated type.
fn incoming(program: &Program, names: &Names<'_>, ty: &Ty, value: &str) -> Option<String> {
    match ty {
        Ty::Text => Some([value, ".to_string()"].concat()),
        Ty::Object(_) => Some(["Ref::from_node(", value, ")"].concat()),
        Ty::Enum(of) => {
            let item = program.enumeration(*of)?;
            let mut out = String::from("match ");
            out.push_str(value);
            out.push_str(" { ");
            for case in &item.cases {
                let name = [&names.enumeration(*of), "::", &names.case(*of, case.id)].concat();
                out.push_str(&[&case.discriminant.to_string(), " => ", &name, ", "].concat());
            }
            out.push_str("_ => return support::refuse(), }");
            Some(out)
        }
        _ => Some(String::from(value)),
    }
}

fn outgoing(ty: &Ty, value: &str) -> String {
    match ty {
        Ty::Text => ["GString::from(", value, ".as_str())"].concat(),
        Ty::Enum(_) => [value, " as i64"].concat(),
        Ty::Object(_) => [value, ".node()"].concat(),
        _ => String::from(value),
    }
}

pub(super) fn write(w: &mut Writer, program: &Program, names: &Names<'_>) {
    w.block("//! Engine surface of the main document.");
    w.block("#![allow(dead_code, unused_imports)]");
    w.block("use godot::prelude::*;");
    w.block("use crate::{functions, support};\nuse crate::support::Ref;");
    w.block("use crate::types::*;");
    w.line("");
    w.block("#[derive(GodotClass)]");
    w.block("#[class(init)]");
    w.block("pub struct Functions;");
    w.line("");
    w.block("#[godot_api]");
    w.open("impl Functions {");
    w.block("/// Why the last call from the engine on this thread returned the default of\n/// its result without computing it, or an empty text when it did not fail.\n#[func]\nfn fault_kind() -> GString {\n    match support::last_fault() {\n        Some(fault) => GString::from(format!(\"{:?}\", fault.kind).as_str()),\n        None => GString::new(),\n    }\n}");
    w.block("/// The site of the graph that raised that fault, or -1.\n#[func]\nfn fault_site() -> i64 {\n    support::last_fault().map_or(-1, |fault| i64::from(fault.site))\n}");
    for function in program
        .functions
        .iter()
        .filter(|held| exposed(held, program))
    {
        method(w, program, names, function, false, &ident(&function.name));
    }
    w.close("}");
}

pub(super) fn method(
    w: &mut Writer,
    program: &Program,
    names: &Names<'_>,
    function: &Function,
    in_class: bool,
    engine: &str,
) {
    let mut params = Vec::new();
    let mut args = Vec::new();
    let skip = usize::from(in_class);
    if in_class {
        params.push(String::from("this: Gd<Self>"));
        args.push(String::from("Ref::of(&this)"));
    }
    for id in function.params.iter().skip(skip) {
        let Some(held) = function.local(*id) else {
            continue;
        };
        let name = local(function, *id);
        params.push([name.as_str(), ": ", engine_ty(&held.ty)].concat());
        let Some(converted) = incoming(program, names, &held.ty, &name) else {
            return;
        };
        args.push(converted);
    }
    let returns = match function.results.as_slice() {
        [] => String::new(),
        [only] => [" -> ", engine_ty(only)].concat(),
        _ => String::from(" -> VarArray"),
    };
    w.block(if in_class {
        "#[func(gd_self)]"
    } else {
        "#[func]"
    });
    w.open(&["fn ", engine, "(", &params.join(", "), ")", &returns, " {"].concat());
    let default = match function.results.as_slice() {
        [] => "return",
        [_] => "return Default::default()",
        _ => "return VarArray::new()",
    };
    w.line("support::clear_fault();");
    let site = function.site.number().to_string();
    // What the engine hands in is checked at the boundary: a float that is not
    // finite never reaches generated code, which assumes finite values.
    for id in function.params.iter().skip(skip) {
        let Some(held) = function.local(*id) else {
            continue;
        };
        if held.ty == Ty::Float {
            let name = local(function, *id);
            w.open(&["if !", &name, ".is_finite() {"].concat());
            let fault = [
                "support::report(support::Fault { site: ",
                &site,
                ", kind: support::FaultKind::NotFinite });",
            ];
            w.line(&fault.concat());
            w.line(&[default, ";"].concat());
            w.close("}");
        }
    }
    if super::body::leaf(function) {
        w.open(&["if let Err(fault) = support::probe(", &site, ") {"].concat());
        w.line("support::report(fault);");
        w.line(&[default, ";"].concat());
        w.close("}");
    }
    let call = [
        "functions::",
        &names.of(function),
        "(",
        &args.join(", "),
        ")",
    ]
    .concat();
    w.open(&["match ", &call, " {"].concat());
    match function.results.as_slice() {
        [] => w.line("Ok(()) => {}"),
        [only] => w.line(&["Ok(value) => ", &outgoing(only, "value"), ","].concat()),
        many => {
            let bindings: Vec<String> = (0..many.len())
                .map(|at| ["r", &at.to_string()].concat())
                .collect();
            let items: Vec<String> = many
                .iter()
                .zip(&bindings)
                .map(|(ty, name)| outgoing(ty, name))
                .collect();
            w.line(
                &[
                    "Ok((",
                    &bindings.join(", "),
                    ")) => varray![",
                    &items.join(", "),
                    "],",
                ]
                .concat(),
            );
        }
    }
    w.open("Err(fault) => {");
    w.line("support::report(fault);");
    match function.results.as_slice() {
        [] => {}
        [_] => w.line("Default::default()"),
        _ => w.line("VarArray::new()"),
    }
    w.close("}");
    w.close("}");
    w.close("}");
}
