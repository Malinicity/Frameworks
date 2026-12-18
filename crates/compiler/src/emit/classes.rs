//! Classes as engine classes: one `Node` class for each authored class,
//! holding its members, declaring its signals and exposing its methods.
//!
//! Methods are plain functions that take the instance as a reference (see
//! `functions`); the class only forwards the engine's calls to them, without
//! holding a borrow of itself while they run, so a method can call back into
//! its own instance. Handlers are connected when the instance is ready, and
//! the continuations of their waits are advanced by the instance's own
//! processing step, so they follow its scene time.

use super::contract::{Auxiliary, auxiliaries, callable};
use super::facade::{engine_ty, method};
use super::frame::Needs;
use super::imports::Need;
use super::names::{Names, ident, is_snake};
use super::ty;
use super::writer::Writer;
use crate::ir::{Class, Function, Program, Variant};
use crate::refusal::Refusal;
use std::collections::BTreeSet;

pub(super) fn write(
    w: &mut Writer,
    program: &Program,
    names: &Names<'_>,
    needs: &Needs,
) -> Result<(), Refusal> {
    for class in &program.classes {
        one(w, (program, names, needs), class)?;
    }
    w.head("Classes of the documents.");
    Ok(())
}

/// The handlers of a class in the order they are connected: by the order
/// their signals are declared and, for one signal, by where they are stored.
pub(super) fn handlers<'p>(program: &'p Program, class: &Class) -> Vec<&'p Function> {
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
pub(super) fn resumes<'p>(program: &'p Program, class: &Class) -> Vec<&'p Function> {
    let belongs = |held: &&Function| {
        held.owner == Some(class.id) && matches!(held.variant, Variant::Resume { .. })
    };
    program.functions.iter().filter(belongs).collect()
}

fn one(w: &mut Writer, held: (&Program, &Names<'_>, &Needs), class: &Class) -> Result<(), Refusal> {
    let (program, names, needs) = held;
    let name = names.class(class.id);
    let (events, waiting) = (handlers(program, class), resumes(program, class));
    w.require(Need::Godot);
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
        w.require(Need::Support);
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
    w.open(&["pub fn ", &Auxiliary::Cancel.name(), "(&mut self) {"].concat());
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
        let labels: Vec<&str> = signal
            .params
            .iter()
            .map(|(label, _)| label.as_str())
            .collect();
        let params: Vec<String> = signal_params(&labels)
            .into_iter()
            .zip(&signal.params)
            .map(|(label, (_, ty))| [label.as_str(), ": ", engine_ty(ty)].concat())
            .collect();
        w.block("#[signal]");
        w.line(&["fn ", &ident(&signal.name), "(", &params.join(", "), ");"].concat());
    }
    for function in callable(program, class) {
        let engine = ident(&function.name);
        let rust = if is_snake(&engine) {
            engine.clone()
        } else {
            names.of(function)
        };
        method(w, held, function, true, [&engine, &rust])?;
    }
    for auxiliary in auxiliaries(program, class) {
        match auxiliary {
            Auxiliary::Handler(_, function) => {
                method(w, held, function, true, [&auxiliary.name(); 2])?;
            }
            Auxiliary::Wake(_, part) => {
                let ring = names.waits_of(part);
                w.block("#[func]");
                w.open(&["fn ", &auxiliary.name(), "(&mut self) {"].concat());
                w.line(&["if self.", &ring, ".wake() {"].concat());
                let due = Auxiliary::Resume.name();
                w.line(&["    self.base_mut().call_deferred(\"", &due, "\", &[]);"].concat());
                w.line("}");
                w.close("}");
            }
            // Written around these.
            Auxiliary::Resume | Auxiliary::Cancel => {}
        }
    }
    if !waiting.is_empty() {
        resume_due(w, (program, names, needs), &waiting)?;
    }
    w.close("}");
    w.line("");
    Ok(())
}

/// The signal a resume part waits for, when it waits for one.
pub(super) fn signal_of(part: &Function) -> Option<visual::graph::SymbolId> {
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
    w.require(Need::Support);
    let name = names.signal(class.id, signal);
    let method = Auxiliary::Wake(at, part).name();
    // The wake takes nothing of what the signal carries. The engine refuses to
    // unbind no argument, so a signal that carries none is connected as it is.
    let unbound = match arity {
        0 => String::new(),
        _ => [".unbind(", &arity.to_string(), ")"].concat(),
    };
    let handler = [
        "Callable::from_object_method(&this, \"",
        &method,
        "\")",
        &unbound,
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
                "Callable::from_object_method(&this, \"",
                &Auxiliary::Handler(at, function).name(),
                "\")",
            ]
            .concat();
            // A node that is made ready again keeps the connection it has; one
            // the engine refuses is a fault, not something to ignore.
            let name = names.signal(class.id, signal);
            w.require(Need::Support);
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
        // A step the engine could not have meant advances no timer.
        w.line("let delta = delta as f32;");
        w.open("if !(0.0..=f32::MAX).contains(&delta) {");
        let refused = [
            "support::report(support::Fault { site: ",
            &class.site.number().to_string(),
            ", kind: support::FaultKind::NotFinite });",
        ];
        w.line(&refused.concat());
        w.line("return;");
        w.close("}");
        w.line("let mut due = false;");
        for part in waiting {
            w.line(&["due |= self.", &names.waits_of(part), ".advance(delta);"].concat());
        }
        w.line("if due {");
        let due = Auxiliary::Resume.name();
        w.line(&["    self.base_mut().call_deferred(\"", &due, "\", &[]);"].concat());
        w.line("}");
        w.close("}");
    }
    w.close("}");
    w.line("");
}

/// Resume continuations that are due, earliest first, holding no borrow of
/// the instance while one runs.
fn resume_due(
    w: &mut Writer,
    (_, names, needs): (&Program, &Names<'_>, &Needs),
    waiting: &[&Function],
) -> Result<(), Refusal> {
    w.require(Need::Support);
    w.require(Need::Functions);
    w.block("#[func(gd_self)]");
    w.open(&["fn ", &Auxiliary::Resume.name(), "(mut this: Gd<Self>) {"].concat());
    w.line("let horizon = support::horizon();");
    w.open("loop {");
    // What a continuation ran may have freed the instance.
    w.line("if !this.is_instance_valid() { return; }");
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
        let mut args = vec![String::from("crate::support::Ref::of(&this)")];
        args.extend(items);
        let call = [
            "support::probe(",
            &needs.of(names, part)?.to_string(),
            ", ",
            &part.site.number().to_string(),
            ").and_then(|()| functions::",
            &names.of(part),
            "(",
            &args.join(", "),
            "))",
        ]
        .concat();
        w.open(if count == 0 {
            "if let Some(_) = taken {"
        } else {
            "if let Some(held) = taken {"
        });
        w.line("support::clear_fault();");
        w.open(&["match ", &call, " {"].concat());
        w.line("Ok(()) => support::clear_fault(),");
        w.line("Err(fault) => support::report(fault),");
        w.close("}");
        w.close("}");
        w.close("}");
    }
    w.line("_ => break,");
    w.close("}");
    w.close("}");
    w.close("}");
    Ok(())
}

/// How a signal's parameters are spelled in Rust: by their own label where it
/// is one, else by their place, never twice the same. The engine sees them as
/// positions only.
fn signal_params(labels: &[&str]) -> Vec<String> {
    let kept: Vec<Option<String>> = labels
        .iter()
        .map(|label| Some(ident(label)).filter(|name| is_snake(name)))
        .collect();
    let mut taken: BTreeSet<String> = kept.iter().flatten().cloned().collect();
    let mut used = BTreeSet::new();
    let spell = |(at, own): (usize, Option<String>)| {
        if let Some(name) = own.filter(|name| used.insert(name.clone())) {
            return name;
        }
        let mut name = ["arg", &at.to_string()].concat();
        while !taken.insert(name.clone()) {
            name.push('_');
        }
        name
    };
    kept.into_iter().enumerate().map(spell).collect()
}
