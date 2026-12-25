//! The `AnimationTree` a class makes of its state machine: direct calls of the
//! engine that build an `AnimationNodeStateMachine` over the clips and blend
//! spaces of the author's player, under an `AnimationNodeBlendTree` when layers
//! lie over it. The engine runs it; nothing of it is run here.
//!
//! The tree is made once, when the instance is ready and after its
//! `Construction`. At each step the parameters are given the values of the
//! variables of their names and the root motion is taken. A comparison of a
//! number is a condition of the tree of its own, given its answer at each step.
//!
//! The engine takes, of the transitions that could be, the one with the lowest
//! priority number and, of those with the same, the one added last: they are
//! added newest first, so that the oldest wins. It chooses before it looks at
//! the switch mode, so one that waits for the end would keep a condition from
//! being heard until then: the model numbers those after every other, and its
//! `precedence` is the number given here. An alias is one transition from each
//! state it stands for.
//!
//! The notifies and curves of its clips are in `marks`.

use super::imports::Need;
use super::names::Names;
use super::ty;
use super::writer::Writer;
use crate::ir::{Class, Machine};
use visual::semantic::{
    AnimationCondition, AnimationState, AnimationTransition, PartId, transition_sources,
};

mod feed;
mod marks;
mod motion;

pub(super) use feed::{feed, is_fed};
pub(super) use marks::fields;

/// The field that keeps the tree once it is made.
pub(super) const TREE: &str = "animation_tree";

const NEW: &str = "godot::classes::AnimationNodeStateMachine";
const CLIP: &str = "godot::classes::AnimationNodeAnimation";
const JOIN: &str = "godot::classes::AnimationNodeStateMachineTransition";
const MODES: &str = "godot::classes::animation_node_state_machine_transition::";

/// The line that makes the tree of `class` under `this`.
pub(super) fn call(names: &Names<'_>, class: &Class) -> String {
    [&names.machine(class.id), "(&this);"].concat()
}

fn found(w: &mut Writer, machine: &Machine, marks: &[marks::Marked<'_>]) {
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
    let states = machine.states.iter();
    let states = states.map(|held| ("state", &held.name, &held.motion));
    let layers = machine.layers.iter();
    let layers = layers.map(|held| ("layer", &held.name, &held.motion));
    for (kind, name, motion) in states.chain(layers) {
        for clip in motion.clips() {
            let quoted = ty::quoted(clip);
            w.open(&["if !player.has_animation(", &quoted, ") {"].concat());
            let lost = [
                "The AnimationPlayer has no clip ",
                clip,
                " of the ",
                kind,
                " ",
                name,
                ".",
            ];
            report(w, &lost.concat(), &site);
            w.line("whole = false;");
            w.close("}");
        }
    }
    motion::branches(w, machine, &site);
    marks::checks(w, marks, &site);
    w.open("if !whole {");
    w.line("return;");
    w.close("}");
    marks::copies(w, marks, &site);
}

fn report(w: &mut Writer, told: &str, site: &str) {
    let fault = ["support::failed(", &ty::quoted(told), ", ", site, ")"];
    w.line(&["support::report(", &fault.concat(), ");"].concat());
}

fn state(w: &mut Writer, held: &AnimationState, marks: &[marks::Marked<'_>]) {
    let local = ["s", &held.id.0.to_string()].concat();
    motion::node(w, &local, &held.motion, &|point, clip| {
        marks::played(marks, held.id, point, clip)
    });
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

/// The condition of the tree that is true while the comparison of `held` holds.
/// No variable can have this name.
fn compared(held: PartId) -> String {
    ["compare-", &held.0.to_string()].concat()
}

fn transition(w: &mut Writer, machine: &Machine, held: &AnimationTransition) {
    let Some(to) = name_of(machine, held.to) else {
        return;
    };
    let fade = ty::float(held.fade.get());
    let mut set = Vec::from([["held.set_xfade_time(", &fade, " as f32);"].concat()]);
    let waits = match held.condition {
        AnimationCondition::Parameter(id) => {
            let flag = machine.parameters.iter().find(|flag| flag.id == id);
            let Some(flag) = flag else {
                return;
            };
            Some(flag.name.clone())
        }
        AnimationCondition::Compare { .. } => Some(compared(held.id)),
        AnimationCondition::AtEnd => {
            let mode = ["held.set_switch_mode(", MODES, "SwitchMode::AT_END);"];
            set.push(mode.concat());
            // A clip that loops has no end for the engine without this.
            set.push(String::from("held.set_break_loop_at_end(true);"));
            None
        }
    };
    if let Some(name) = waits {
        let name = ty::quoted(&name);
        set.push(["held.set_advance_condition(", &name, ");"].concat());
    }
    let (priority, _) = held.precedence();
    set.push(["held.set_priority(", &priority.to_string(), ");"].concat());
    for from in transition_sources(&machine.states, *held) {
        join(w, (&from.name, to), &set);
    }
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
    let marks = marks::marked(machine);
    found(w, machine, &marks);
    w.line(&["let mut machine = ", NEW, "::new_gd();"].concat());
    for held in &machine.states {
        if held.motion.alias().is_none() {
            state(w, held, &marks);
        }
    }
    join(w, ("Start", entry), &[]);
    // Newest first: see the head of this module.
    for held in machine.transitions.iter().rev() {
        transition(w, machine, held);
    }
    w.line("let mut tree = godot::classes::AnimationTree::new_alloc();");
    w.line("tree.set_name(\"AnimationTree\");");
    if machine.layers.is_empty() {
        w.line("tree.set_tree_root(&machine);");
    } else {
        motion::layers(w, machine, &marks);
        w.line("tree.set_tree_root(&root);");
    }
    if let Some(root) = &machine.root {
        let track = ty::quoted(&root.track);
        w.line(&["tree.set_root_motion_track(", &track, ");"].concat());
    }
    w.line("this.clone().add_child(&tree);");
    marks::libraries(w, &marks, &machine.site.number().to_string());
    w.line("tree.set_active(true);");
    motion::weights(w, machine);
    feed::start(w, names, class, machine);
    w.line(&["this.clone().bind_mut().", TREE, " = Some(tree);"].concat());
    marks::keep(w, &marks);
    w.close("}");
    w.line("");
}
