//! What the engine calls on an instance by itself: when it is ready, at each
//! step, and whatever other method of its engine class an author implements.
//!
//! Each of those methods is written once. It does the work of the generated
//! class first, then runs the author's function, so an author who writes
//! `_ready` or `_process` never replaces what the class needs. No borrow of the
//! instance is held while the author's function runs.

use super::animations;
use super::classes::{base_of, is_node};
use super::contract::Auxiliary;
use super::cross::{Cross, Edge};
use super::facade::{Given, hook, itself, run};
use super::imports::Need;
use super::names::Names;
use super::timelines::{self, ticks};
use super::widgets;
use super::writer::Writer;
use crate::ir::{Class, Function, SignalId, Variant, Woken};
use crate::refusal::Refusal;
use visual::semantic::{Clock, Passing};

/// The signal a resume part waits for, when it waits for one.
pub(super) const fn signal_of(part: &Function) -> Option<SignalId> {
    match part.variant {
        Variant::Resume {
            by: Woken::Signal(signal),
            ..
        } => Some(signal),
        _ => None,
    }
}

/// Whether something other than time wakes a resume part.
pub(super) const fn is_woken(part: &Function) -> bool {
    !matches!(
        part.variant,
        Variant::Resume {
            by: Woken::Time,
            ..
        }
    )
}

const READY: &str = "ready";
const PROCESS: &str = "process";
const PHYSICS: &str = "physics_process";

/// The name the binding gives the method the engine calls `name`.
fn rust_name(name: &str) -> String {
    let plain = name.strip_prefix('_').map_or(name, |rest| rest);
    crate::native::method(plain)
}

pub(super) fn write(
    w: &mut Writer,
    given: Given<'_>,
    class: &Class,
    (events, waiting): (&[&Function], &[&Function]),
    fields: &[String],
) -> Result<(), Refusal> {
    let (program, names, _) = given;
    let own = |held: &&Function| held.owner == Some(class.id) && held.hook.is_some();
    let hooks: Vec<(String, &Function)> = program
        .functions
        .iter()
        .filter(own)
        .filter_map(|held| Some((rust_name(&held.hook.as_ref()?.name), held)))
        .collect();
    let steps = !waiting.is_empty();
    let built = crate::construct::of(program, class.id);
    let moves = !class.timelines.is_empty();
    let shown = class.widget.is_some();
    let (idle, physics) = (ticks(class, Clock::Idle), ticks(class, Clock::Physics));
    let (animated, fed) = (class.machine.is_some(), animations::fed_at(class));
    let followed = widgets::follow_call(names, class);
    // What needs the instance to be ready, and what needs it at each step.
    let readied = shown || animated;
    let stepped = steps || idle || fed == Some(Clock::Idle) || followed.is_some();
    let pressed = physics || fed == Some(Clock::Physics);
    if hooks.is_empty() && !moves && events.is_empty() && !steps && built.is_none() && !readied {
        return Ok(());
    }
    let of = |name: &str| {
        let found = hooks.iter().find(|(held, _)| held == name);
        found.map(|(_, function)| *function)
    };
    let seam = ["I", &base_of(class)].concat();
    w.uses().engine(&seam);
    w.block("#[godot_api]");
    w.open(&["impl ", &seam, " for ", &names.class(class.id), " {"].concat());
    let prepare = |w: &mut Writer| {
        if shown {
            w.line(&widgets::call(names, class));
        }
        ready(w, names, (events, [stepped, pressed]));
        if let Some(function) = built {
            w.open("{");
            run(w, given, function, (&[], &[]), [Edge::Own; 2])?;
            w.close("}");
        }
        // After the construction, which may have made the player.
        if animated {
            w.line(&animations::call(names, class));
        }
        if let Some(call) = &followed {
            // After what moves the actor and the camera in the same frame.
            w.line("this.clone().set_process_priority(1_000_000);");
            w.line(call);
        }
        Ok(())
    };
    if !is_node(class) {
        if !events.is_empty() {
            begin(w, names, (&base_of(class), events), fields);
        }
        for (name, function) in &hooks {
            hook(w, given, function, name, |_| Ok(()))?;
        }
        w.close("}");
        w.line("");
        return Ok(());
    }
    match of(READY) {
        Some(function) => hook(w, given, function, READY, prepare)?,
        None if steps || moves || !events.is_empty() || built.is_some() || readied => {
            w.block("#[func(gd_self)]");
            w.open("fn ready(this: Gd<Self>) {");
            prepare(w)?;
            w.close("}");
        }
        None => {}
    }
    let advance = |w: &mut Writer| {
        if steps || idle {
            checked(w, class);
        }
        advance(w, names, waiting);
        timelines::advance(w, given, class, Clock::Idle)?;
        if fed == Some(Clock::Idle) {
            animations::feed(w, names, class);
        }
        if let Some(call) = &followed {
            w.line(call);
        }
        Ok(())
    };
    let press = |w: &mut Writer| {
        if pressed {
            checked(w, class);
        }
        timelines::advance(w, given, class, Clock::Physics)?;
        if fed == Some(Clock::Physics) {
            animations::feed(w, names, class);
        }
        Ok(())
    };
    match of(PROCESS) {
        Some(function) => hook(w, given, function, PROCESS, advance)?,
        None if stepped => {
            w.block("#[func(gd_self)]");
            // Giving the parameters their values takes no time.
            let time = if steps || idle { "p1" } else { "_p1" };
            w.open(&["fn process(this: Gd<Self>, ", time, ": f64) {"].concat());
            advance(w)?;
            w.close("}");
        }
        None => {}
    }
    match of(PHYSICS) {
        Some(function) => hook(w, given, function, PHYSICS, press)?,
        None if pressed => {
            w.block("#[func(gd_self)]");
            w.open("fn physics_process(this: Gd<Self>, p1: f64) {");
            press(w)?;
            w.close("}");
        }
        None => {}
    }
    for (name, function) in &hooks {
        if ![READY, PROCESS, PHYSICS].contains(&name.as_str()) {
            hook(w, given, function, name, |_| Ok(()))?;
        }
    }
    w.close("}");
    w.line("");
    Ok(())
}

/// Connect `signal` to a method of the instance. A node that is made ready
/// again keeps the connection it has.
fn connection(w: &mut Writer, names: &Names<'_>, (signal, site): (SignalId, u32), method: &str) {
    w.require(Need::Support);
    let line = [
        "support::connect(&this, \"",
        &names.signal(signal),
        "\", &Callable::from_object_method(&this, \"",
        method,
        ", ",
        &site.to_string(),
        ");",
    ];
    w.line(&line.concat());
}

/// The beginning of an object that is no node and hears its own signals.
fn begin(
    w: &mut Writer,
    names: &Names<'_>,
    (base, events): (&str, &[&Function]),
    fields: &[String],
) {
    w.open(&["fn init(base: Base<", base, ">) -> Self {"].concat());
    w.line("let this = base.to_init_gd();");
    handlers(w, names, events);
    w.open("Self {");
    w.line("base,");
    for field in fields {
        w.line(field);
    }
    w.close("}");
    w.close("}");
}

/// What a generated class does when it is ready, before its author's code.
fn ready(w: &mut Writer, names: &Names<'_>, (events, [steps, physics]): (&[&Function], [bool; 2])) {
    if steps {
        w.line("this.clone().set_process(true);");
    }
    if physics {
        w.line("this.clone().set_physics_process(true);");
    }
    handlers(w, names, events);
}

fn handlers(w: &mut Writer, names: &Names<'_>, events: &[&Function]) {
    for (at, function) in events.iter().enumerate() {
        if let Variant::Handler { signal, .. } = function.variant {
            let method = [&Auxiliary::Handler(at, function).name(), "\")"].concat();
            connection(w, names, (signal, function.site.number()), &method);
        }
    }
}

/// The method a signal calls for one continuation that waits for it, with the
/// order of that continuation and what the signal carries.
pub(super) fn wake(w: &mut Writer, (program, names, _): Given<'_>, part: &Function, name: &str) {
    let site = part.site.number().to_string();
    let cross = Cross {
        names,
        edge: Edge::Own,
        site: &site,
    };
    let carried = signal_of(part).and_then(|id| program.signal(id));
    let carried = carried.map_or(&[][..], |held| &held.params);
    let (mut params, mut taken) = (Vec::new(), Vec::new());
    for (at, (_, ty)) in carried.iter().enumerate() {
        let label = ["a", &at.to_string()].concat();
        let spelled = cross.spelled((ty, Passing::Natural));
        params.push([", ", &label, ": ", &spelled].concat());
        taken.push(cross.taken((ty, Passing::Natural), &label));
    }
    w.block("#[func(gd_self)]");
    let head = [
        "fn ",
        name,
        "(mut this: Gd<Self>, order: i64",
        &params.concat(),
        ") {",
    ];
    w.open(&head.concat());
    let given = super::body::tuple(&taken);
    w.line(&["match support::attempt(|| Ok(", &given, ")) {"].concat());
    w.line("    Ok(given) => {");
    let ring = names.waits_of(part);
    w.line(
        &[
            "        if this.bind_mut().",
            &ring,
            ".wake(order, given) {",
        ]
        .concat(),
    );
    let due = Auxiliary::Resume.name();
    w.line(&["            this.call_deferred(\"", &due, "\", &[]);"].concat());
    w.line("        }");
    w.line("    }");
    w.line("    Err(fault) => support::report(fault),");
    w.line("}");
    w.close("}");
}

/// Refuse a step the engine could not have meant.
fn checked(w: &mut Writer, class: &Class) {
    w.require(Need::Support);
    w.open("if !(0.0..=f64::MAX).contains(&p1) {");
    let refused = [
        "support::report(support::Fault { site: ",
        &class.site.number().to_string(),
        ", kind: support::FaultKind::NotFinite });",
    ];
    w.line(&refused.concat());
    w.line("return;");
    w.close("}");
}

/// Let the waits of the instance see one step of its time.
fn advance(w: &mut Writer, names: &Names<'_>, waiting: &[&Function]) {
    if waiting.is_empty() {
        return;
    }
    w.open("let due = {");
    w.line("let mut held = this.clone();");
    w.line("let mut held = held.bind_mut();");
    w.line("let mut due = false;");
    for part in waiting {
        w.line(&["due |= held.", &names.waits_of(part), ".advance(p1);"].concat());
    }
    w.line("due");
    w.close("};");
    w.open("if due {");
    let due = Auxiliary::Resume.name();
    w.line(&["this.clone().call_deferred(\"", &due, "\", &[]);"].concat());
    w.close("}");
}

/// Resume continuations that are due, earliest first, holding no borrow of
/// the instance while one runs.
pub(super) fn resume_due(
    w: &mut Writer,
    (program, names, needs): Given<'_>,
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
    w.line("let mut best: Option<(i64, usize)> = None;");
    for (at, part) in waiting.iter().enumerate() {
        let ring = names.waits_of(part);
        w.line(&["if let Some(order) = object.", &ring, ".peek(horizon)"].concat());
        w.line(
            &[
                "    && best.is_none_or(|held| order < held.0) { best = Some((order, ",
                &at.to_string(),
                ")); }",
            ]
            .concat(),
        );
    }
    w.line("best");
    w.close("};");
    w.line("let Some((_, ring)) = next else { break };");
    w.open("match ring {");
    for (at, part) in waiting.iter().enumerate() {
        let owner = part
            .owner
            .ok_or(Refusal::internal("a wait outside a class"))?;
        let own = itself(program, owner);
        w.open(&[&at.to_string(), " => {"].concat());
        w.line(
            &[
                "let taken = this.bind_mut().",
                &names.waits_of(part),
                ".take(horizon);",
            ]
            .concat(),
        );
        let kept = super::classes::kept(program, part);
        let items = |from: &str, count: usize| -> Vec<String> {
            let each = (0..count).map(|index| [from, &index.to_string()].concat());
            each.collect()
        };
        let mut items_held = items("held.", kept);
        if is_woken(part) {
            let carried = signal_of(part).and_then(|signal| program.signal(signal));
            let carried = carried.map_or(0, |held| held.params.len());
            items_held.extend(["done", "late"].map(String::from));
            items_held.extend(items("given.", carried));
        }
        let mut args = vec![String::from(own)];
        args.extend(items_held);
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
        let held = if kept == 0 { "_" } else { "held" };
        let ended = if is_woken(part) { "ended" } else { "_" };
        w.open(&["if let Some((", held, ", ", ended, ")) = taken {"].concat());
        if is_woken(part) {
            let carried = signal_of(part).and_then(|signal| program.signal(signal));
            let empty = carried.is_none_or(|held| held.params.is_empty());
            let given = if empty { "()" } else { "given" };
            w.line(&["let (done, late, ", given, ") = ended.parts();"].concat());
        }
        w.line("support::clear_fault();");
        w.line(&["let ran = ", &call, ";"].concat());
        // The continuation is over; an activation whose instance it freed
        // ends normally.
        w.line("#[cfg(debug_assertions)]");
        w.line("crate::trace::finished(ran.as_ref().is_err_and(|fault| fault.kind != support::FaultKind::Gone));");
        w.open("match ran {");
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
