//! Classes as engine classes: one `Node` class for each authored class,
//! holding its members, declaring its signals and exposing its methods.
//!
//! Methods are plain functions that take the instance as a reference (see
//! `functions`); the class only forwards the engine's calls to them, without
//! holding a borrow of itself while they run, so a method can call back into
//! its own instance. Handlers are connected when the instance is ready, and
//! the continuations of their waits are advanced by the instance's own
//! processing step, so they follow its scene time.

use super::facade::{crossing, engine_ty, method};
use super::imports::{Imports, PRELUDE};
use super::names::{Names, ident, is_snake};
use super::ty;
use super::writer::Writer;
use crate::ir::{Class, Function, Program, Variant};

pub(super) fn write(w: &mut Writer, program: &Program, names: &Names<'_>) {
    for class in &program.classes {
        one(w, program, names, class);
    }
    let uses = Imports::new(&w.text)
        .module("crate::functions")
        .module("crate::support")
        .name("crate::collections", "OrderedMap")
        .name("crate::collections", "OrderedSet")
        .name("crate::support", "Ref")
        .when("crate::types", "*", types_of(program, names))
        .when("godot::prelude", "*", PRELUDE)
        .text();
    w.head("Classes of the documents.", &uses);
}

/// The names of the structures and enumerations a module may use.
pub(super) fn types_of(program: &Program, names: &Names<'_>) -> Vec<String> {
    let structures = program
        .structures
        .iter()
        .map(|item| names.structure(item.id));
    let enumerations = program
        .enumerations
        .iter()
        .map(|item| names.enumeration(item.id));
    structures.chain(enumerations).collect()
}

/// The handlers of a class in the order they are connected: by the order
/// their signals are declared and, for one signal, by where they are stored.
fn handlers<'p>(program: &'p Program, class: &Class) -> Vec<&'p Function> {
    let mut found: Vec<&Function> = program
        .functions
        .iter()
        .filter(|held| {
            held.owner == Some(class.id) && matches!(held.variant, Variant::Handler { .. })
        })
        .collect();
    let rank = |function: &Function| match function.variant {
        Variant::Handler { signal, .. } => class.signals.iter().position(|held| held.id == signal),
        _ => None,
    };
    found.sort_by_key(|function| rank(function));
    found
}

/// The parts that continue a handler after a wait, with their storage.
fn resumes<'p>(program: &'p Program, class: &Class) -> Vec<&'p Function> {
    let belongs = |held: &&Function| {
        held.owner == Some(class.id) && matches!(held.variant, Variant::Resume { .. })
    };
    program.functions.iter().filter(belongs).collect()
}

fn one(w: &mut Writer, program: &Program, names: &Names<'_>, class: &Class) {
    let name = names.class(class.id);
    let (events, waiting) = (handlers(program, class), resumes(program, class));
    w.block("#[derive(GodotClass)]");
    w.block(
        &[
            "#[class(init, base=Node, rename=",
            &ident(&class.name),
            ")]",
        ]
        .concat(),
    );
    w.open_at(class.site, &["pub struct ", &name, " {"].concat());
    w.line("base: Base<Node>,");
    for member in &class.members {
        w.line(&["#[init(val = ", &ty::constant(names, &member.init), ")]"].concat());
        let line = [
            "pub ",
            &names.member(class.id, member.id),
            ": ",
            &ty::ty(names, &member.ty),
            ",",
        ];
        w.line(&line.concat());
    }
    for part in &waiting {
        let held: Vec<String> = part
            .params
            .iter()
            .skip(1)
            .filter_map(|id| part.local(*id))
            .map(|local| ty::ty(names, &local.ty))
            .collect();
        w.line("#[init(val = support::Waits::new())]");
        let field = names.waits_of(part);
        w.line(
            &[
                "pub ",
                &field,
                ": support::Waits<",
                &super::body::tuple(&held),
                ">,",
            ]
            .concat(),
        );
    }
    w.close("}");
    w.line("");
    w.open(&["impl ", &name, " {"].concat());
    w.open("pub fn cancel_waits(&mut self) {");
    for part in &waiting {
        w.line(&["self.", &names.waits_of(part), ".cancel();"].concat());
    }
    w.close("}");
    w.close("}");
    w.line("");
    if !events.is_empty() || !waiting.is_empty() {
        lifecycle(w, names, class, &events, &waiting);
    }
    w.block("#[godot_api]");
    w.open(&["impl ", &name, " {"].concat());
    for signal in &class.signals {
        let params: Vec<String> = signal
            .params
            .iter()
            .enumerate()
            .map(|(at, (label, ty))| {
                [
                    signal_param(label, at),
                    String::from(": "),
                    String::from(engine_ty(ty)),
                ]
                .concat()
            })
            .collect();
        w.block("#[signal]");
        w.line(&["fn ", &ident(&signal.name), "(", &params.join(", "), ");"].concat());
    }
    let methods = program
        .functions
        .iter()
        .filter(|held| held.owner == Some(class.id) && held.variant == Variant::Plain);
    for function in methods {
        let params = function.params.iter().skip(1);
        let callable = params
            .clone()
            .all(|id| function.local(*id).is_some_and(|held| crossing(&held.ty)));
        if callable && function.results.iter().all(crossing) {
            let engine = ident(&function.name);
            let rust = if is_snake(&engine) {
                engine.clone()
            } else {
                names.of(function)
            };
            method(w, program, names, function, true, [&engine, &rust]);
        }
    }
    for (at, function) in events.iter().enumerate() {
        method(
            w,
            program,
            names,
            function,
            true,
            [&["handler_", &at.to_string()].concat(); 2],
        );
    }
    for (at, part) in waiting.iter().enumerate() {
        if signal_of(part).is_some() {
            let ring = names.waits_of(part);
            w.block("#[func]");
            w.open(&["fn wake_", &at.to_string(), "(&mut self) {"].concat());
            w.line(&["if self.", &ring, ".wake() {"].concat());
            w.line("    self.base_mut().call_deferred(\"resume_due\", &[]);");
            w.line("}");
            w.close("}");
        }
    }
    if !waiting.is_empty() {
        resume_due(w, names, &waiting);
    }
    w.close("}");
    w.line("");
}

/// The signal a resume part waits for, when it waits for one.
fn signal_of(part: &Function) -> Option<visual::graph::SymbolId> {
    match part.variant {
        Variant::Resume { signal, .. } => signal,
        _ => None,
    }
}

/// Connect the signal an instance waits for to the method that wakes its waits.
fn wake_connection(
    w: &mut Writer,
    names: &Names<'_>,
    class: &Class,
    (at, part): (usize, &Function),
    signal: visual::graph::SymbolId,
) {
    let arity = class
        .signals
        .iter()
        .find(|held| held.id == signal)
        .map_or(0, |held| held.params.len());
    let name = names.signal(class.id, signal);
    let method = ["wake_", &at.to_string()].concat();
    let handler = [
        "Callable::from_object_method(&this, \"",
        &method,
        "\").unbind(",
        &arity.to_string(),
        ")",
    ]
    .concat();
    let connect = [
        "{ let wake = ",
        &handler,
        "; if !self.base().is_connected(\"",
        &name,
        "\", &wake) && self.base_mut().connect(\"",
        &name,
        "\", &wake) != godot::global::Error::OK { support::report(support::Fault { site: ",
        &part.site.number().to_string(),
        ", kind: support::FaultKind::Signal }); } }",
    ];
    w.line(&connect.concat());
}

fn lifecycle(
    w: &mut Writer,
    names: &Names<'_>,
    class: &Class,
    events: &[&Function],
    waiting: &[&Function],
) {
    w.block("#[godot_api]");
    w.open(&["impl INode for ", &names.class(class.id), " {"].concat());
    w.open("fn ready(&mut self) {");
    if !waiting.is_empty() {
        w.line("self.base_mut().set_process(true);");
    }
    if !events.is_empty() || waiting.iter().any(|part| signal_of(part).is_some()) {
        w.line("let this = self.to_gd();");
    }
    // A wake is connected before any handler, so a wait that a handler arms
    // while a signal is delivered is not woken by that same delivery.
    for (at, part) in waiting.iter().enumerate() {
        if let Some(signal) = signal_of(part) {
            wake_connection(w, names, class, (at, part), signal);
        }
    }
    for (at, function) in events.iter().enumerate() {
        if let Variant::Handler { signal, .. } = function.variant {
            let callable = [
                "Callable::from_object_method(&this, \"handler_",
                &at.to_string(),
                "\")",
            ]
            .concat();
            // A node that is made ready again keeps the connection it has; one
            // the engine refuses is a fault, not something to ignore.
            let name = names.signal(class.id, signal);
            let connect = [
                "{ let handler = ",
                &callable,
                "; if !self.base().is_connected(\"",
                &name,
                "\", &handler) && self.base_mut().connect(\"",
                &name,
                "\", &handler) != godot::global::Error::OK { support::report(support::Fault { site: ",
                &function.site.number().to_string(),
                ", kind: support::FaultKind::Signal }); } }",
            ];
            w.line(&connect.concat());
        }
    }
    w.close("}");
    if !waiting.is_empty() {
        w.open("fn process(&mut self, delta: f64) {");
        w.line("let mut due = false;");
        for part in waiting {
            w.line(
                &[
                    "due |= self.",
                    &names.waits_of(part),
                    ".advance(delta as f32);",
                ]
                .concat(),
            );
        }
        w.line("if due {");
        w.line("    self.base_mut().call_deferred(\"resume_due\", &[]);");
        w.line("}");
        w.close("}");
    }
    w.close("}");
    w.line("");
}

/// Resume continuations that are due, earliest first, holding no borrow of
/// the instance while one runs.
fn resume_due(w: &mut Writer, names: &Names<'_>, waiting: &[&Function]) {
    w.block("#[func(gd_self)]");
    w.open("fn resume_due(mut this: Gd<Self>) {");
    w.line("let horizon = support::horizon();");
    w.open("loop {");
    w.open("let next = {");
    w.line("let object = this.bind();");
    w.line("let mut best: Option<(u64, usize)> = None;");
    for (at, part) in waiting.iter().enumerate() {
        let ring = names.waits_of(part);
        w.line(&["if let Some(order) = object.", &ring, ".peek(horizon) {"].concat());
        w.line(
            &[
                "    if best.is_none_or(|held| order < held.0) { best = Some((order, ",
                &at.to_string(),
                ")); }",
            ]
            .concat(),
        );
        w.line("}");
    }
    w.line("best");
    w.close("};");
    w.line("let Some((_, ring)) = next else { break };");
    w.open("match ring {");
    for (at, part) in waiting.iter().enumerate() {
        w.open(&[&at.to_string(), " => {"].concat());
        w.line(
            &[
                "let taken = this.bind_mut().",
                &names.waits_of(part),
                ".take(horizon);",
            ]
            .concat(),
        );
        let count = part.params.len().saturating_sub(1);
        let items: Vec<String> = (0..count)
            .map(|index| ["held.", &index.to_string()].concat())
            .collect();
        let mut args = vec![String::from("Ref::of(&this)")];
        args.extend(items);
        let call = ["functions::", &names.of(part), "(", &args.join(", "), ")"].concat();
        w.line(
            &[
                if count == 0 {
                    "if let Some(_) = taken { if let Err(fault) = "
                } else {
                    "if let Some(held) = taken { if let Err(fault) = "
                },
                &call,
                " { support::report(fault); } }",
            ]
            .concat(),
        );
        w.close("}");
    }
    w.line("_ => break,");
    w.close("}");
    w.close("}");
    w.close("}");
}

/// How a signal's parameter is spelled in Rust; the engine does not see it
/// as anything but a position.
fn signal_param(label: &str, at: usize) -> String {
    let name = ident(label);
    if is_snake(&name) {
        name
    } else {
        ["arg", &at.to_string()].concat()
    }
}
