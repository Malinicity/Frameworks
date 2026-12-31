//! The audio buses a scene names. A node answers with the first bus for a name the engine has
//! not, and its scene would then be saved without it. A game may add buses when it runs, so
//! every name a loaded scene says, and every one an edit states as such, is added to the engine
//! of the tool, which ends with its run.

use godot::classes::{AudioServer, PackedScene, SceneState};
use godot::prelude::*;
use std::collections::BTreeSet;

/// The properties of the engine's nodes that name a bus.
const HELD: [&str; 3] = ["bus", "audio_bus_name", "reverb_bus_name"];

/// Whether `property` names a bus.
pub(super) fn holds(property: &str) -> bool {
    HELD.contains(&property)
}

pub(super) fn declare(name: &str) {
    let mut server = AudioServer::singleton();
    if name.is_empty() || server.get_bus_index(name) >= 0 {
        return;
    }
    server.add_bus();
    let last = server.get_bus_count() - 1;
    server.set_bus_name(last, name);
}

/// Declare every bus that the scene, and what it is made of, says.
pub(super) fn declare_saved(scene: &Gd<PackedScene>) {
    let mut waiting: Vec<Gd<SceneState>> = scene.get_state().into_iter().collect();
    let mut seen = BTreeSet::new();
    while let Some(state) = waiting.pop() {
        if !seen.insert(state.instance_id().to_i64()) {
            continue;
        }
        for node in 0..state.get_node_count() {
            for property in 0..state.get_node_property_count(node) {
                let name = state.get_node_property_name(node, property).to_string();
                if !holds(&name) {
                    continue;
                }
                let value = state.get_node_property_value(node, property);
                if let Ok(bus) = value.try_to::<StringName>() {
                    declare(&bus.to_string());
                }
            }
            let inner = state.get_node_instance(node);
            waiting.extend(inner.and_then(|held| held.get_state()));
        }
    }
}
