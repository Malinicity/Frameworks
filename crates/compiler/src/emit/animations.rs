//! The `AnimationTree` a class makes of its state machine: direct calls of the
//! engine that build an `AnimationNodeStateMachine` over the clips of the
//! author's player. The engine runs it; nothing of it is run here.
//!
//! The tree is made once, when the instance is ready and after its
//! `Construction`. At each step the parameters are given the values of the
//! variables of their names.
//!
//! The engine takes, of the transitions that could be, the one with the lowest
//! priority number and, of those with the same, the one added last: they are
//! added newest first, so that the oldest wins. It chooses before it looks at
//! the switch mode, so one that waits for the end would keep a flag from being
//! heard until then: those are numbered after every one that waits for a flag.

use super::imports::Need;
use super::names::Names;
use super::ty;
use super::writer::Writer;
use crate::ir::{Class, Flag, Machine};
use visual::semantic::{AnimationCondition, AnimationState, AnimationTransition, PartId};

/// The field that keeps the tree once it is made.
pub(super) const TREE: &str = "animation_tree";

/// What is added to the priority of a transition that waits for the end.
const AFTER_FLAGS: i32 = 256;

const NEW: &str = "godot::classes::AnimationNodeStateMachine";
const CLIP: &str = "godot::classes::AnimationNodeAnimation";
const JOIN: &str = "godot::classes::AnimationNodeStateMachineTransition";
const MODES: &str = "godot::classes::animation_node_state_machine_transition::";

/// The line that makes the tree of `class` under `this`.
pub(super) fn call(names: &Names<'_>, class: &Class) -> String {
    [&names.machine(class.id), "(&this);"].concat()
}

/// Whether the tree of `class` has parameters to be given at each step.
pub(super) fn is_fed(class: &Class) -> bool {
    class
        .machine
        .as_ref()
        .is_some_and(|held| !held.flags.is_empty())
}

/// The variable of the engine's tree that a parameter is.
fn condition(flag: &Flag) -> String {
    ty::quoted(&["parameters/conditions/", &flag.name].concat())
}

/// The lines that give the tree of `class` the values of its parameters.
pub(super) fn feed(w: &mut Writer, names: &Names<'_>, class: &Class) {
    let Some(machine) = class.machine.as_ref().filter(|_| is_fed(class)) else {
        return;
    };
    w.require(Need::Support);
    let values = machine.flags.iter();
    let values = values.map(|flag| ["held.", &names.member(class.id, flag.member)].concat());
    let values: Vec<String> = values.collect();
    w.open("let fed = {");
    w.line("let held = this.bind();");
    let tree = [
        "held.",
        TREE,
        ".clone().map(|tree| (tree, [",
        &values.join(", "),
        "]))",
    ];
    w.line(&tree.concat());
    w.close("};");
    w.open("if let Some((mut tree, values)) = fed {");
    let paths = machine.flags.iter();
    let paths = paths.map(|flag| ["support::name(", &condition(flag), ")"].concat());
    let paths: Vec<String> = paths.collect();
    let each = ["for (name, value) in [", &paths.join(", "), "]"];
    w.open(&[&each.concat(), ".iter().zip(values) {"].concat());
    w.line("tree.set(name, &value.to_variant());");
    w.close("}");
    w.close("}");
}

fn found(w: &mut Writer, machine: &Machine) {
    let site = machine.site.number().to_string();
    let path = ty::quoted(&machine.player);
    let lost = ["There is no AnimationPlayer at ", &machine.player, "."].concat();
    let found = [
        "let Some(player) = this.try_get_node_as::<godot::classes::AnimationPlayer>(",
        &path,
        ") else {",
    ];
    w.open(&found.concat());
    report(w, &lost, &site);
    w.line("return;");
    w.close("};");
    // Every clip that is missing is told, and then no tree is made.
    w.line("let mut whole = true;");
    for state in &machine.states {
        let clip = ty::quoted(&state.clip);
        w.open(&["if !player.has_animation(", &clip, ") {"].concat());
        let lost = [
            "The AnimationPlayer has no clip ",
            &state.clip,
            " of the state ",
            &state.name,
            ".",
        ];
        report(w, &lost.concat(), &site);
        w.line("whole = false;");
        w.close("}");
    }
    w.open("if !whole {");
    w.line("return;");
    w.close("}");
}

fn report(w: &mut Writer, told: &str, site: &str) {
    let fault = ["support::failed(", &ty::quoted(told), ", ", site, ")"];
    w.line(&["support::report(", &fault.concat(), ");"].concat());
}

fn state(w: &mut Writer, held: &AnimationState) {
    let local = ["s", &held.id.0.to_string()].concat();
    w.line(&["let mut ", &local, " = ", CLIP, "::new_gd();"].concat());
    let clip = ty::quoted(&held.clip);
    w.line(&[&local, ".set_animation(", &clip, ");"].concat());
    let name = ty::quoted(&held.name);
    w.line(&["machine.add_node(", &name, ", &", &local, ");"].concat());
}

/// One transition of the engine from `from` to `to`, with what `set` gives it.
fn join(w: &mut Writer, (from, to): (&str, &str), set: &[String]) {
    w.open("{");
    w.line(&["let mut held = ", JOIN, "::new_gd();"].concat());
    let auto = ["held.set_advance_mode(", MODES, "AdvanceMode::AUTO);"];
    w.line(&auto.concat());
    for line in set {
        w.line(line);
    }
    let ends = [&ty::quoted(from), ", ", &ty::quoted(to)].concat();
    w.line(&["machine.add_transition(", &ends, ", &held);"].concat());
    w.close("}");
}

fn name_of(machine: &Machine, id: PartId) -> Option<&str> {
    let found = machine.states.iter().find(|held| held.id == id);
    found.map(|held| &*held.name)
}

fn transition(w: &mut Writer, machine: &Machine, held: &AnimationTransition) {
    let ends = name_of(machine, held.from).zip(name_of(machine, held.to));
    let Some(ends) = ends else {
        return;
    };
    let fade = ty::float(held.fade.get());
    let mut set = Vec::from([["held.set_xfade_time(", &fade, " as f32);"].concat()]);
    let priority = i32::from(held.priority);
    let priority = match held.condition {
        AnimationCondition::Parameter(id) => {
            let flag = machine.flags.iter().find(|flag| flag.id == id);
            let Some(flag) = flag else {
                return;
            };
            let name = ty::quoted(&flag.name);
            set.push(["held.set_advance_condition(", &name, ");"].concat());
            priority
        }
        AnimationCondition::AtEnd => {
            let mode = ["held.set_switch_mode(", MODES, "SwitchMode::AT_END);"];
            set.push(mode.concat());
            // A clip that loops has no end for the engine without this.
            set.push(String::from("held.set_break_loop_at_end(true);"));
            priority.saturating_add(AFTER_FLAGS)
        }
    };
    set.push(["held.set_priority(", &priority.to_string(), ");"].concat());
    join(w, ends, &set);
}

/// The function that makes the tree of `class` under its instance, once.
pub(super) fn write(w: &mut Writer, names: &Names<'_>, class: &Class) {
    let Some(machine) = &class.machine else {
        return;
    };
    let Some(entry) = name_of(machine, machine.entry) else {
        return;
    };
    w.require(Need::Godot);
    w.require(Need::Support);
    let head = [
        "fn ",
        &names.machine(class.id),
        "(this: &Gd<",
        &names.class(class.id),
        ">) {",
    ];
    w.open_at(machine.site, &head.concat());
    w.open(&["if this.bind().", TREE, ".is_some() {"].concat());
    w.line("return;");
    w.close("}");
    found(w, machine);
    w.line(&["let mut machine = ", NEW, "::new_gd();"].concat());
    for held in &machine.states {
        state(w, held);
    }
    join(w, ("Start", entry), &[]);
    // Newest first: see the head of this module.
    for held in machine.transitions.iter().rev() {
        transition(w, machine, held);
    }
    w.line("let mut tree = godot::classes::AnimationTree::new_alloc();");
    w.line("tree.set_name(\"AnimationTree\");");
    w.line("tree.set_tree_root(&machine);");
    w.line("this.clone().add_child(&tree);");
    w.line("let path = tree.get_path_to(&player);");
    w.line("tree.set_animation_player(&path);");
    w.line("tree.set_active(true);");
    w.line(&["this.clone().bind_mut().", TREE, " = Some(tree);"].concat());
    w.close("}");
    w.line("");
}
