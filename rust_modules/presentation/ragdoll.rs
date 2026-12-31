//! The ragdoll of a dead character, as Unreal: the physical bones authored under
//! its skeleton (the `Ragdoll` simulator of its visual scene) take the body over,
//! the death impulse pushes the first of them and the body falls on the floor.
//! Which bones, their shapes, masses and limits are the scene's; the push and the
//! time to settle are the row `Default` of `RagdollRule`.

use godot::classes::node::ProcessMode;
use godot::classes::{Node, PhysicalBone3D, PhysicalBoneSimulator3D};
use godot::global::godot_error;
use godot::prelude::*;

/// Lets the character under `visual` fall, pushed by `struck` m/s. False when it
/// has no ragdoll.
pub fn fall(visual: &Gd<Node>, struck: Vector3) -> bool {
    let Some(rule) = crate::data::ragdoll_rule::row("Default") else {
        godot_error!("ragdoll: RagdollRule has no row Default");
        return false;
    };
    // A weapon may bring a skeleton of its own: it has no ragdoll.
    let Some(mut simulator) = visual
        .find_child_ex("Ragdoll")
        .owned(false)
        .done()
        .and_then(|node| node.try_cast::<PhysicalBoneSimulator3D>().ok())
    else {
        return false;
    };
    let first = simulator
        .get_children()
        .iter_shared()
        .find_map(|node| node.try_cast::<PhysicalBone3D>().ok());
    simulator.physical_bones_start_simulation();
    // Unreal gives the impulse to the root body as a change of its velocity.
    if let Some(mut body) = first {
        let mass = body.get_mass();
        body.apply_central_impulse(struck * mass * rule.impulse_scale as f32);
    }
    // The body has lain long enough: it stays as it is.
    let mut timer = simulator
        .get_tree()
        .create_timer_ex(rule.seconds)
        .process_always(false)
        .done();
    let settle = simulator
        .callable("set_process_mode")
        .bind(&[ProcessMode::DISABLED.to_variant()]);
    timer.connect("timeout", &settle);
    true
}
