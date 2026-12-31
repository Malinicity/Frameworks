//! The auras of the passive spells the player has in its slots.

use godot::classes::{CharacterBody3D, GpuParticles3D, INode3D, Node3D};
use godot::prelude::*;

use super::super::super::session::CombatSession;
use super::super::Looks;
use super::{CAST_ACTIONS, kit};

/// Shows the auras of the passives in their slots; each child of the aura scene
/// has the name of its spell row.
#[derive(GodotClass)]
#[class(init, base=Node3D)]
pub struct SpellAuras {
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for SpellAuras {
    fn physics_process(&mut self, _delta: f64) {
        let Some(session) = self
            .base()
            .get_tree()
            .get_first_node_in_group("session")
            .and_then(|node| node.try_cast::<CombatSession>().ok())
        else {
            return;
        };
        let equipped: Vec<String> = session.bind().run.as_ref().map_or_else(Vec::new, |run| {
            (0..CAST_ACTIONS.len())
                .filter_map(|slot| run.passive_slot(slot).map(str::to_string))
                .collect()
        });
        let Some(scene) = self.base().get_child(0) else {
            return;
        };
        for child in scene.get_children().iter_shared() {
            let name = child.get_name().to_string();
            let Ok(mut aura) = child.try_cast::<GpuParticles3D>() else {
                continue;
            };
            let on = equipped.contains(&name);
            if aura.is_emitting() != on {
                aura.set_emitting(on);
            }
        }
    }
}

/// Puts the aura node under the player, at the feet.
pub fn wear(body: &Gd<CharacterBody3D>, looks: &Looks) {
    let held = kit(looks);
    let Some(scene) = held.auras.as_ref().and_then(|scene| scene.instantiate()) else {
        return;
    };
    let mut node = SpellAuras::new_alloc();
    node.add_child(&scene);
    body.clone().add_child(&node);
}
