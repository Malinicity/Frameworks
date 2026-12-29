//! The speeds of a machine. A state with one of its own is, in the state
//! machine, a blend tree of what it plays under an `AnimationNodeTimeScale`, so
//! the parameters of what it plays hang one node deeper. The speed of the whole
//! machine is another over all it plays, layers too. A state of a speed below
//! zero plays backwards by the play mode of its nodes and is scaled by its
//! size; a parameter below zero scales below zero.

use super::super::ty;
use super::super::writer::Writer;
use super::motion::STATES;
use crate::ir::Machine;
use visual::graph::Float;
use visual::semantic::AnimationState;

/// What a paced state calls, in its blend tree, what it plays.
const MOTION: &str = "motion";
/// What a blend tree calls its `AnimationNodeTimeScale`.
pub(super) const SPEED: &str = "speed";
pub(super) const SCALE: &str = "godot::classes::AnimationNodeTimeScale";
const TREE_ROOT: &str = "godot::classes::AnimationNodeBlendTree";
/// The parameter that says how fast the whole machine plays.
pub(super) const WHOLE: &str = "parameters/speed/scale";

/// Whether the state machine is a node of a blend tree, under layers or a speed.
pub(super) fn in_tree(machine: &Machine) -> bool {
    !machine.layers.is_empty() || machine.speed_parameter.is_some()
}

/// The way to the state machine among the parameters.
pub(super) fn states_path(machine: &Machine) -> String {
    if in_tree(machine) {
        [STATES, "/"].concat()
    } else {
        String::new()
    }
}

fn state_path(machine: &Machine, state: &AnimationState) -> String {
    ["parameters/", &states_path(machine), &state.name].concat()
}

/// The parameters of the node that plays what `state` does.
pub(super) fn played_path(machine: &Machine, state: &AnimationState) -> String {
    let path = state_path(machine, state);
    if state.is_paced() {
        [&path, "/", MOTION].concat()
    } else {
        path
    }
}

/// The parameter that says how fast `state` plays.
pub(super) fn scale_path(machine: &Machine, state: &AnimationState) -> String {
    [&state_path(machine, state), "/", SPEED, "/scale"].concat()
}

/// The lines that put the node `local` of a state under a `TimeScale`, and make
/// `local` the blend tree of both.
pub(super) fn wrap(w: &mut Writer, local: &str) {
    let (motion, speed) = (ty::quoted(MOTION), ty::quoted(SPEED));
    w.open(&["let ", local, " = {"].concat());
    w.line(&["let mut paced = ", TREE_ROOT, "::new_gd();"].concat());
    w.line(&["paced.add_node(", &motion, ", &", local, ");"].concat());
    w.line(&["paced.add_node(", &speed, ", &", SCALE, "::new_gd());"].concat());
    w.line(&["paced.connect_node(", &speed, ", 0, ", &motion, ");"].concat());
    w.line(&["paced.connect_node(\"output\", 0, ", &speed, ");"].concat());
    w.line("paced");
    w.close("};");
}

/// The lines that give each state of a speed of its own, that no parameter
/// moves, its speed.
pub(super) fn start(w: &mut Writer, machine: &Machine) {
    let fixed = machine.states.iter().filter(|state| {
        state.motion.alias().is_none()
            && state.speed_parameter.is_none()
            && state.speed != Float::ONE
    });
    for state in fixed {
        w.open("{");
        let speed = ty::float(state.speed.get().abs());
        w.line(&["let speed: f64 = ", &speed, ";"].concat());
        let path = ty::quoted(&scale_path(machine, state));
        w.line(&["tree.set(", &path, ", &speed.to_variant());"].concat());
        w.close("}");
    }
}
