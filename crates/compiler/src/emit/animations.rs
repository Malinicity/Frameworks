//! The `AnimationTree` a class makes of its state machine: direct calls of the
//! engine that build an `AnimationNodeStateMachine` over the clips and blend
//! spaces of the author's player, under an `AnimationNodeBlendTree` when layers
//! lie over it. The engine runs it; nothing of it is run here.
//!
//! The tree is made once, when the instance is ready and after its
//! `Construction`. At each step the parameters are given the values of the
//! variables of their names and the root motion is taken; what a transition
//! waits for is in `waits` and how fast each thing plays in `pace`. A machine
//! of the physics step has a tree that the engine does not advance: the
//! instance advances it at each physics step.
//!
//! The engine takes, of the transitions that could be, the one with the lowest
//! priority number and, of those with the same, the one added last: they are
//! added newest first, so that the oldest wins. It chooses before it looks at
//! the switch mode, so one that waits for the end would keep a condition from
//! being heard until then: the model numbers those after every other, and its
//! `precedence` is the number given here. An alias is one transition from each
//! state it stands for.
//!
//! The notifies and curves of its clips are in `marks`, and when a machine of
//! the idle step reads them in `applied`.

use super::imports::Need;
use super::names::Names;
use super::ty;
use super::writer::Writer;
use crate::ir::{Class, Machine};
use visual::semantic::{AnimationState, AnimationTransition, Clock, PartId, transition_sources};

mod applied;
mod feed;
mod marks;
mod motion;
mod pace;
mod waits;

pub(super) use feed::{fed_at, feed};
pub(super) use marks::fields;

/// The field that keeps the tree once it is made.
pub(super) const TREE: &str = "animation_tree";

const NEW: &str = "godot::classes::AnimationNodeStateMachine";
const CLIP: &str = "godot::classes::AnimationNodeAnimation";
const JOIN: &str = "godot::classes::AnimationNodeStateMachineTransition";
const MODES: &str = "godot::classes::animation_node_state_machine_transition::";
const MANUAL: &str = "godot::classes::animation_mixer::AnimationCallbackModeProcess::MANUAL";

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
    // Every clip that is missing is told, and then no tree is made, unless it
    // is of a state the instance may be without.
    w.line("let mut whole = true;");
    for held in machine.states.iter().filter(|held| held.optional) {
        let asked = held
            .motion
            .clips()
            .map(|clip| ["player.has_animation(", &ty::quoted(clip), ")"].concat());
        let asked: Vec<String> = asked.collect();
        w.line(&["let ", &has(held.id), " = ", &asked.join(" && "), ";"].concat());
    }
    let states = machine.states.iter().filter(|held| !held.optional);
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

/// The local that says whether the instance has the optional state `id`.
fn has(id: PartId) -> String {
    ["has_s", &id.0.to_string()].concat()
}

fn report(w: &mut Writer, told: &str, site: &str) {
    let fault = ["support::failed(", &ty::quoted(told), ", ", site, ")"];
    w.line(&["support::report(", &fault.concat(), ");"].concat());
}

fn state(w: &mut Writer, held: &AnimationState, marks: &[marks::Marked<'_>], at: &motion::At<'_>) {
    if held.optional {
        w.open(&["if ", &has(held.id), " {"].concat());
    }
    let local = ["s", &held.id.0.to_string()].concat();
    let played = (&held.motion, held.is_reversed());
    let named = |point, clip: &str| marks::played(marks, held.id, point, clip);
    motion::node(w, &local, played, (&named, at));
    if held.is_paced() {
        pace::wrap(w, &local);
    }
    let name = ty::quoted(&held.name);
    w.line(&["machine.add_node(", &name, ", &", &local, ");"].concat());
    if held.optional {
        w.close("}");
    }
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
    let Some(to) = name_of(machine, held.to) else {
        return;
    };
    let Some(waited) = waits::condition(machine, held) else {
        return;
    };
    let fade = ty::float(held.fade.get());
    let mut set = Vec::from([["held.set_xfade_time(", &fade, " as f32);"].concat()]);
    if held.waits_for_end() {
        let mode = ["held.set_switch_mode(", MODES, "SwitchMode::AT_END);"];
        set.push(mode.concat());
        // A clip that loops has no end for the engine without this.
        set.push(String::from("held.set_break_loop_at_end(true);"));
    }
    if let Some(name) = waited {
        let name = ty::quoted(&name);
        set.push(["held.set_advance_condition(", &name, ");"].concat());
    }
    let (priority, _) = held.precedence();
    set.push(["held.set_priority(", &priority.to_string(), ");"].concat());
    for from in transition_sources(&machine.states, held) {
        // A transition is made only where both states it joins are.
        let ends = machine.states.iter();
        let ends = ends.filter(|end| end.optional && (end.id == from.id || end.id == held.to));
        let there: Vec<String> = ends.map(|end| has(end.id)).collect();
        if !there.is_empty() {
            w.open(&["if ", &there.join(" && "), " {"].concat());
        }
        join(w, (&from.name, to), &set);
        if !there.is_empty() {
            w.close("}");
        }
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
    // A bound point is where the instance's variable says when the tree is made.
    let at = |id: PartId| {
        let value = feed::value_of(names, class, feed::variable(machine, id)?);
        Some(["{ let held = this.bind(); ", &value, " as f32 }"].concat())
    };
    for held in &machine.states {
        if held.motion.alias().is_none() {
            state(w, held, &marks, &at);
        }
    }
    join(w, ("Start", entry), &[]);
    // Newest first: see the head of this module.
    for held in machine.transitions.iter().rev() {
        transition(w, machine, held);
    }
    w.line("let mut tree = godot::classes::AnimationTree::new_alloc();");
    w.line("tree.set_name(\"AnimationTree\");");
    if pace::in_tree(machine) {
        motion::layers(w, machine, &marks, &at);
        w.line("tree.set_tree_root(&root);");
    } else {
        w.line("tree.set_tree_root(&machine);");
    }
    if let Some(root) = &machine.root {
        let track = ty::quoted(&root.track);
        w.line(&["tree.set_root_motion_track(", &track, ");"].concat());
    }
    if machine.clock == Clock::Physics {
        w.line(&["tree.set_callback_mode_process(", MANUAL, ");"].concat());
    }
    // A discrete track is played as the player plays it: a tree of the engine
    // sets it every frame unless told, which a one-shot property warns of.
    w.line("tree.set_callback_mode_discrete(player.get_callback_mode_discrete());");
    w.line("this.clone().add_child(&tree);");
    marks::libraries(w, &marks, &machine.site.number().to_string());
    w.line("tree.set_active(true);");
    motion::weights(w, machine);
    pace::start(w, machine);
    if machine.clock == Clock::Idle && feed::reads(machine) {
        applied::hear(w, machine);
    }
    feed::start(w, names, class, machine);
    w.line(&["this.clone().bind_mut().", TREE, " = Some(tree);"].concat());
    marks::keep(w, &marks);
    w.close("}");
    w.line("");
}
