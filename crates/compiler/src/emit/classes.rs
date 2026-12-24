//! Classes as engine classes: one for each authored class, extending the
//! engine class it names and holding its members, declaring its signals and exposing its methods.
//!
//! Methods are plain functions that take the instance as a reference (see
//! `functions`); the class only forwards the engine's calls to them, without
//! holding a borrow of itself while they run, so a method can call back into
//! its own instance. Handlers are connected when the instance is ready, and
//! the continuations of their waits are advanced by the instance's own
//! processing step, so they follow its scene time.

use super::animations;
use super::contract::{Auxiliary, auxiliaries, callable};
use super::cross::{Cross, Edge};
use super::exported;
use super::facade::{Given, called, method, method_after};
use super::imports::Need;
use super::lifecycle;
use super::names::{ident, is_snake};
use super::ty;
use super::widgets;
use super::writer::Writer;
use crate::ir::{Class, Function, Program, Variant};
use crate::refusal::Refusal;
use std::collections::BTreeSet;
use visual::semantic::Passing;

pub(super) fn write(w: &mut Writer, given: Given<'_>) -> Result<(), Refusal> {
    for class in given.0.built() {
        one(w, given, class)?;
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
        Variant::Handler { signal, .. } => {
            let own = class.signals.iter().position(|held| held.id == signal.id);
            own.filter(|_| signal.owner == class.id)
        }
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

/// How many of what `part` takes after its instance was kept for it; the rest
/// is what the wait gives.
pub(super) fn kept(program: &Program, part: &Function) -> usize {
    let taken = part.params.len().saturating_sub(1);
    if !lifecycle::is_woken(part) {
        return taken;
    }
    let carried = lifecycle::signal_of(part).and_then(|id| program.signal(id));
    taken.saturating_sub(carried.map_or(0, |held| held.params.len()) + 2)
}

pub(super) fn is_node(class: &Class) -> bool {
    class.engine.is_empty() || class.engine.iter().any(|name| name == "Node")
}

/// The engine class `class` extends.
/// The field by which a Debug build hears that an instance was freed, and what
/// an initializer of its own, where `begins`, gives it.
fn noted(w: &mut Writer, begins: bool) -> Vec<String> {
    const DEBUG: &str = "#[cfg(debug_assertions)]";
    w.line(DEBUG);
    if !begins {
        w.line("#[init(val = crate::shows::Gone)]");
    }
    w.line("_gone: crate::shows::Gone,");
    if !begins {
        return Vec::new();
    }
    vec![
        String::from(DEBUG),
        String::from("_gone: crate::shows::Gone,"),
    ]
}

pub(super) fn base_of(class: &Class) -> String {
    let base = class.engine.first();
    crate::native::class(base.map_or("Node", String::as_str))
}

fn one(w: &mut Writer, held: Given<'_>, class: &Class) -> Result<(), Refusal> {
    let (program, names, _) = held;
    let name = names.class(class.id);
    let (events, waiting) = (handlers(program, class), resumes(program, class));
    let base = base_of(class);
    w.require(Need::Godot);
    w.uses().engine(&base);
    w.block("#[derive(GodotClass)]");
    // A node connects its handlers when it is ready. Any other object hears
    // from the moment it is made, so its beginning is written out.
    let begins = !events.is_empty() && !is_node(class);
    w.block(
        &[
            if begins {
                "#[class(base="
            } else {
                "#[class(init, base="
            },
            &base,
            ", rename=",
            &ident(&class.name),
            ")]",
        ]
        .concat(),
    );
    w.open_at(class.site, &["pub struct ", &name, " {"].concat());
    w.line(&["base: Base<", &base, ">,"].concat());
    let mut fields = Vec::new();
    let mut starts = |w: &mut Writer, name: &str, value: String| {
        if begins {
            fields.push([name, ": ", &value, ","].concat());
        } else {
            w.line(&["#[init(val = ", &value, ")]"].concat());
        }
    };
    for member in &class.members {
        let value = ty::constant(names, &member.init);
        starts(w, &names.member(class.id, member.id), value);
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
        let kept = kept(program, part);
        let types = part.params.iter().skip(1);
        let types = types.filter_map(|id| part.local(*id));
        let mut held: Vec<String> = types.map(|local| ty::ty(names, &local.ty)).collect();
        // After what was kept come two flags and what the signal carries.
        let given = held.split_off(kept.min(held.len()));
        let given = given.get(2..).map(super::body::tuple);
        w.require(Need::Support);
        let field = names.waits_of(part);
        starts(w, &field, String::from("support::Waits::new()"));
        w.line(
            &[
                "pub ",
                &field,
                ": support::Waits<",
                &super::body::tuple(&held),
                &given.map_or_else(String::new, |given| [", ", &given].concat()),
                ">,",
            ]
            .concat(),
        );
    }
    for timeline in &class.timelines {
        w.require(Need::Support);
        let field = names.player(timeline.id);
        let playing = timeline.held.starts.to_string();
        starts(w, &field, ["support::Player::new(", &playing, ")"].concat());
        w.line(&["pub ", &field, ": support::Player,"].concat());
    }
    if class.widget.is_some() {
        starts(w, widgets::MADE, String::from("false"));
        w.line(&[widgets::MADE, ": bool,"].concat());
    }
    if class.machine.is_some() {
        starts(w, animations::TREE, String::from("None"));
        let held = ": Option<Gd<godot::classes::AnimationTree>>,";
        w.line(&[animations::TREE, held].concat());
        for (field, ty, start) in animations::fields(class) {
            starts(w, &field, String::from(start));
            w.line(&[&field, ": ", ty, ","].concat());
        }
    }
    let shown = exported::fields(w, held, class);
    fields.extend(shown);
    fields.extend(noted(w, begins));
    w.close("}");
    w.line("");
    widgets::write(w, (program, names), class);
    animations::write(w, names, class);
    w.open(&["impl ", &name, " {"].concat());
    w.open(&["pub fn ", &Auxiliary::Cancel.name(), "(&mut self) {"].concat());
    for part in &waiting {
        w.line(&["self.", &names.waits_of(part), ".cancel();"].concat());
    }
    w.close("}");
    w.close("}");
    w.line("");
    lifecycle::write(w, held, class, (&events, &waiting), &fields)?;
    w.block("#[godot_api]");
    w.open(&["impl ", &name, " {"].concat());
    let cross = Cross {
        names,
        edge: Edge::Own,
        site: "0",
    };
    for signal in &class.signals {
        let labels: Vec<&str> = signal
            .params
            .iter()
            .map(|(label, _)| label.as_str())
            .collect();
        let params: Vec<String> = signal_params(&labels)
            .into_iter()
            .zip(&signal.params)
            .map(|(label, (_, ty))| {
                let ty = cross.spelled((ty, Passing::Natural));
                [label.as_str(), ": ", &ty].concat()
            })
            .collect();
        w.block("#[signal]");
        w.line(&["fn ", &ident(&signal.name), "(", &params.join(", "), ");"].concat());
    }
    for function in callable(program, class) {
        let [engine, rust] = called(names, function);
        let constructs = class.widget.is_some() && crate::construct::is_named(&function.name);
        let first = constructs.then(|| widgets::call(names, class));
        method_after(w, held, function, [&engine, &rust], first.as_deref())?;
    }
    for auxiliary in auxiliaries(program, class) {
        match auxiliary {
            Auxiliary::Handler(_, function) | Auxiliary::Widget(_, function) => {
                method(w, held, function, [&auxiliary.name(); 2])?;
            }
            Auxiliary::Construction => widgets::construction(w, names, class),
            Auxiliary::Wake(_, part) => {
                lifecycle::wake(w, held, part, &auxiliary.name());
            }
            // Written around these.
            Auxiliary::Read(..) | Auxiliary::Write(..) => {}
            Auxiliary::Resume | Auxiliary::Cancel => {}
        }
    }
    exported::accessors(w, held, class)?;
    if !waiting.is_empty() {
        lifecycle::resume_due(w, held, &waiting)?;
    }
    w.close("}");
    w.line("");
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
