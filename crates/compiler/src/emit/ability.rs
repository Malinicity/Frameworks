//! Graphs of abilities as Rust: a struct that holds the variables and the waits
//! of one instance, and what makes it an ability of the core. The nodes of the
//! graph are the functions of the document, like those of any class, which are
//! also given the world the ability runs in.

use super::ability_saved::{record, steps};
use super::ability_shared::{borrowed, held_by, shared};
use super::imports::Need;
use super::names::{Names, ident};
use super::ty;
use super::writer::Writer;
use crate::fnv::Fnv;
use crate::ir::{Class, Function, Program, RuleNames, Ty, Variant};
use crate::refusal::Refusal;
use visual::graph::{AbilityEvent, AbilityNode};

pub(super) const CORE: &str = "crate::abilities";
const WORLD: &str = "cx: &mut gas_core::world::AbilityCx<'_>";
/// The field whose drop says an instance was freed, written the same where the
/// struct is declared and where it is made.
const FREED_WHEN: &str = "#[cfg(debug_assertions)]";
const FREED: &str = "_gone: crate::shows::Gone,";

/// Whether the function runs as a graph of an ability, which is given the world.
pub(super) fn runs_in_world(program: &Program, function: &Function) -> bool {
    function
        .owner
        .is_some_and(|class| program.is_ability(class))
}

/// The parameter such a function takes before the instance.
pub(super) fn world(program: &Program, function: &Function) -> Option<String> {
    runs_in_world(program, function).then(|| String::from(WORLD))
}

/// The resume functions of a class, in the order their steps are numbered.
pub(super) fn parts(program: &Program, class: crate::ir::Qual) -> Vec<&Function> {
    let resumes = |held: &&Function| {
        held.owner == Some(class) && matches!(held.variant, Variant::Resume { .. })
    };
    program.functions.iter().filter(resumes).collect()
}

pub(super) fn step_of(names: &Names<'_>, class: crate::ir::Qual) -> String {
    [&names.class(class), "Step"].concat()
}

/// The graphs of abilities of the program, after its classes.
pub(super) fn write(w: &mut Writer, program: &Program, names: &Names<'_>) -> Result<(), Refusal> {
    let graphs: Vec<&Class> = program
        .classes
        .iter()
        .filter(|class| program.is_ability(class.id))
        .collect();
    if graphs.is_empty() {
        return Ok(());
    }
    w.require(Need::Godot);
    for &class in &graphs {
        one(w, program, names, class)?;
    }
    rows(w, &program.rules);
    dispatch(w, names, &graphs);
    Ok(())
}

fn one(w: &mut Writer, program: &Program, names: &Names<'_>, class: &Class) -> Result<(), Refusal> {
    let name = names.class(class.id);
    let step = step_of(names, class.id);
    let parts = parts(program, class.id);
    let kinds: Vec<Vec<(&Ty, bool)>> = parts.iter().map(|part| held_by(part)).collect();
    w.block("#[derive(godot::register::GodotClass)]");
    let renamed = [
        "#[class(no_init, base=RefCounted, rename=",
        &ident(&class.name),
        ")]",
    ];
    w.block(&renamed.concat());
    w.open_at(class.site, &["pub struct ", &name, " {"].concat());
    for member in &class.members {
        let field = names.member(class.id, member.id);
        w.line(&["pub ", &field, ": ", &ty::ty(names, &member.ty), ","].concat());
    }
    let run = [CORE, "::Run<", &step, ">"].concat();
    w.line(&["run: ", &run, ","].concat());
    // A Debug build hears that an instance was freed, as for a class of nodes.
    w.line(FREED_WHEN);
    w.line(FREED);
    w.close("}");
    w.line("");
    w.line("#[derive(Clone)]");
    w.open(&["pub enum ", &step, " {"].concat());
    for (at, types) in kinds.iter().enumerate() {
        let types: Vec<String> = types
            .iter()
            .map(|&(held, is_shared)| {
                let held = ty::ty(names, held);
                if is_shared { shared(&held) } else { held }
            })
            .collect();
        w.line(&[&variant(at, &types), ","].concat());
    }
    w.close("}");
    w.line("");
    w.open(&["impl ", CORE, "::Graph for ", &name, " {"].concat());
    w.line(&["type Step = ", &step, ";"].concat());
    let listens = listens(program, class).to_string();
    w.line(&["const LISTENS: bool = ", &listens, ";"].concat());
    let layout = layout(class, &parts).to_string();
    w.line(&["const LAYOUT: u64 = ", &layout, ";"].concat());
    let fresh = [
        "fn fresh(env: std::rc::Rc<",
        CORE,
        "::Env>) -> godot::obj::Gd<Self> {",
    ];
    w.open(&fresh.concat());
    w.open("godot::obj::Gd::from_object(Self {");
    for member in &class.members {
        let field = names.member(class.id, member.id);
        w.line(&[&field, ": ", &ty::constant(names, &member.init), ","].concat());
    }
    w.line(&["run: ", CORE, "::Run::new(env),"].concat());
    w.line(FREED_WHEN);
    w.line(FREED);
    w.close("})");
    w.close("}");
    w.line(&["fn held(&self) -> &", &run, " { &self.run }"].concat());
    w.line(
        &[
            "fn held_mut(&mut self) -> &mut ",
            &run,
            " { &mut self.run }",
        ]
        .concat(),
    );
    events(w, program, names, class)?;
    resumed(w, program, names, &step, &parts);
    record(w, program, names, class)?;
    steps(w, (program, names), &step, &kinds)?;
    w.close("}");
    w.line("");
    Ok(())
}

/// A variant of the steps: its number and what it keeps.
pub(super) fn variant(at: usize, types: &[String]) -> String {
    let mut out = ["S", &at.to_string()].concat();
    if !types.is_empty() {
        out = [&out, "(", &types.join(", "), ")"].concat();
    }
    out
}

/// What a resume function takes after the instance and before what the wait saw.
pub(super) fn kept(part: &Function) -> Vec<&Ty> {
    let seen = match part.variant {
        Variant::Resume {
            by: crate::ir::Woken::Ability(node),
            ..
        } => node.gives().len() + usize::from(node == AbilityNode::Repeat),
        _ => 0,
    };
    let taken = part.params.iter().skip(1);
    let count = part.params.len().saturating_sub(1 + seen);
    let held = taken.take(count).filter_map(|id| part.local(*id));
    held.map(|local| &local.ty).collect()
}

fn listens(program: &Program, class: &Class) -> bool {
    program.functions.iter().any(|held| {
        held.owner == Some(class.id)
            && matches!(
                held.variant,
                Variant::Event {
                    event: AbilityEvent::InputPressed | AbilityEvent::InputReleased,
                    ..
                }
            )
    })
}

/// What tells one type of a kept value from another.
fn shape(ty: &Ty) -> String {
    match ty {
        Ty::Int => String::from("int"),
        Ty::Float => String::from("float"),
        Ty::Bool => String::from("bool"),
        Ty::Text => String::from("text"),
        Ty::Enum(of) => [
            "case ",
            &of.document.to_string(),
            " ",
            &of.id.number().to_string(),
        ]
        .concat(),
        Ty::List(of) => ["list ", &shape(of)].concat(),
        // Refused before anything is written.
        _ => String::from("other"),
    }
}

/// What a saved step says of the wait it goes on after.
fn at_wait(part: &Function) -> String {
    let Variant::Resume { handler, part, by } = part.variant else {
        return String::new();
    };
    let node = match by {
        crate::ir::Woken::Ability(node) => node.word(),
        _ => "time",
    };
    [&handler.to_string(), " ", &part.to_string(), " ", node].concat()
}

fn layout(class: &Class, parts: &[&Function]) -> u64 {
    let mut hash = Fnv::new();
    for member in &class.members {
        hash.field(member.name.as_bytes());
        hash.field(shape(&member.ty).as_bytes());
    }
    for part in parts {
        hash.field(at_wait(part).as_bytes());
        for ty in kept(part) {
            hash.field(shape(ty).as_bytes());
        }
    }
    hash.finish()
}

fn events(
    w: &mut Writer,
    program: &Program,
    names: &Names<'_>,
    class: &Class,
) -> Result<(), Refusal> {
    let head = [
        "fn event(",
        WORLD,
        ", this: &godot::obj::Gd<Self>, event: ",
        CORE,
        "::Event, told: ",
        CORE,
        "::Told) -> crate::support::Outcome<()> {",
    ];
    w.open(&head.concat());
    w.line("let _ = (&cx, this, &told);");
    w.open("match event {");
    let all = [
        (AbilityEvent::Activated, "Activated"),
        (AbilityEvent::InputPressed, "InputPressed"),
        (AbilityEvent::InputReleased, "InputReleased"),
        (AbilityEvent::Ended, "Ended"),
        (AbilityEvent::Granted, "Granted"),
        (AbilityEvent::Removed, "Removed"),
    ];
    for (event, arm) in all {
        w.open(&[CORE, "::Event::", arm, " => {"].concat());
        let of = |held: &&Function| {
            held.owner == Some(class.id)
                && matches!(held.variant, Variant::Event { event: found, .. } if found == event)
        };
        for function in program.functions.iter().filter(of) {
            let before = vec![String::from("cx"), String::from("this")];
            let mut args = vec![String::from("crate::support::Held::of(this)")];
            let told = match event {
                AbilityEvent::Activated => [
                    "told.level",
                    "told.magnitude",
                    "told.from_event",
                    "told.has_target",
                ]
                .as_slice(),
                AbilityEvent::Ended => ["told.cancelled"].as_slice(),
                _ => &[],
            };
            args.extend(told.iter().map(|held| String::from(*held)));
            let call = names.of(function);
            let args = super::packed::arguments(program, function, before, args);
            let line = ["crate::functions::", &call, "(", &args, ")?;"];
            w.line(&line.concat());
        }
        w.close("}");
    }
    w.close("}");
    w.line("Ok(())");
    w.close("}");
    Ok(())
}

fn resumed(w: &mut Writer, program: &Program, names: &Names<'_>, step: &str, parts: &[&Function]) {
    let head = [
        "fn step(",
        WORLD,
        ", this: &godot::obj::Gd<Self>, step: ",
        step,
        ", woken: ",
        CORE,
        "::Woken) -> crate::support::Outcome<()> {",
    ];
    w.open(&head.concat());
    w.line("let _ = (&cx, this, &woken);");
    // A graph that never waits has no step to go on at.
    if parts.is_empty() {
        w.line("match step {}");
        w.close("}");
        return;
    }
    w.open("match step {");
    for (at, part) in parts.iter().enumerate() {
        let held: Vec<String> = (0..kept(part).len())
            .map(|at| ["v", &at.to_string()].concat())
            .collect();
        let pattern = [step, "::", &variant(at, &held)].concat();
        let before = vec![String::from("cx"), String::from("this")];
        let mut args = vec![String::from("crate::support::Held::of(this)")];
        let borrowed = borrowed(program, part);
        let ids = part.params.iter().skip(1);
        let each = held.into_iter().zip(held_by(part)).zip(ids);
        args.extend(each.map(|((name, (_, is_shared)), id)| {
            if !is_shared {
                name
            } else if borrowed.contains(id) {
                ["&", &name].concat()
            } else {
                // The last repetition has the only hold on it, and takes it.
                ["std::rc::Rc::unwrap_or_clone(", &name, ")"].concat()
            }
        }));
        if let Variant::Resume {
            by: crate::ir::Woken::Ability(node),
            ..
        } = part.variant
        {
            args.extend(node.gives().iter().map(|part| seen(node, part.0)));
            if node == AbilityNode::Repeat {
                args.push(String::from("woken.done"));
            }
        }
        let call = names.of(part);
        let passed = super::packed::arguments(program, part, before, args);
        let line = [
            &pattern,
            " => crate::functions::",
            &call,
            "(",
            &passed,
            ")?,",
        ];
        w.line(&line.concat());
    }
    w.close("}");
    w.line("Ok(())");
    w.close("}");
}

/// Where what a wait saw of the output `name` is.
fn seen(node: AbilityNode, name: &str) -> String {
    let held = match (node, name) {
        (AbilityNode::Repeat, _) => "woken.index",
        (AbilityNode::WaitConfirm, _) => "woken.confirmed",
        _ => "woken.magnitude",
    };
    String::from(held)
}

/// The rows the graphs name, each by its place here.
fn rows(w: &mut Writer, rules: &RuleNames) {
    for (of, held) in [
        ("EFFECTS", &rules.effects),
        ("TAGS", &rules.tags),
        ("ATTRIBUTES", &rules.attributes),
    ] {
        let listed: Vec<String> = held.iter().map(|name| ty::quoted(name)).collect();
        let length = listed.len().to_string();
        let head = ["pub const ABILITY_", of, ": [&str; ", &length, "] = ["];
        w.line(&[&head.concat(), &listed.join(", "), "];"].concat());
    }
}

/// How the content of the game finds a graph by the name of its class.
fn dispatch(w: &mut Writer, names: &Names<'_>, graphs: &[&Class]) {
    w.line("/// The factory of the graph of this class, for the definition that names it.");
    let head = [
        "pub fn ability_graph(name: &str, env: std::rc::Rc<",
        CORE,
        "::Env>) -> Option<std::rc::Rc<",
        CORE,
        "::Factory>> {",
    ];
    w.open(&head.concat());
    w.open("match name {");
    for class in graphs {
        let held = names.class(class.id);
        let name = ty::quoted(&class.name);
        let line = [&name, " => Some(", CORE, "::factory::<", &held, ">(env)),"];
        w.line(&line.concat());
    }
    w.line("_ => None,");
    w.close("}");
    w.close("}");
}
