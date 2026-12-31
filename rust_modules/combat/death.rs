//! What follows `State.Dead` on the actor itself, as Unreal: the body stops,
//! its weapon falls, it dissolves, and an enemy pays its experience and leaves
//! after `CorpseSeconds`.

use godot::classes::base_material_3d::TextureParam;
use godot::classes::node::ProcessMode;
use godot::classes::tween::TweenPauseMode;
use godot::classes::{
    BaseMaterial3D, BoxShape3D, CharacterBody3D, CollisionShape3D, MeshInstance3D, Node,
    PackedScene, RigidBody3D, ShaderMaterial,
};
use godot::global::godot_error;
use godot::prelude::*;
use godot::tools::try_load;

use super::actor::{CombatActor, Parts};
use super::data;

/// Holds the material a dead body dissolves with.
const DISSOLVE: &str = "res://scenes/shared/dissolve.tscn";
/// The physics layers a fallen weapon rests on: the world and the ground.
const FLOOR_MASK: u32 = 1 | 64;

impl CombatActor {
    /// The death, which `State.Dead` tells once.
    pub(super) fn die(&mut self) {
        self.drop_released();
        let archetype = self.archetype_name();
        let Some(parts) = self.parts.as_mut() else {
            return;
        };
        parts.body.set_velocity(Vector3::ZERO);
        parts.body.set_collision_layer(0);
        // Unreal gives the impulse to the root of the ragdoll and a part of it
        // to the weapon.
        let weapon = self.struck * data::constant("WeaponImpulseShare").unwrap_or(0.0) as f32;
        let player = parts.asc.has_tag("Faction.Player");
        parts.asc.cue(if player {
            "Cue.Death.Player"
        } else {
            "Cue.Death.Enemy"
        });
        // The death clip plays even when the game pauses on it.
        if let Some(mut model) = parts.body.get_node_or_null("Visual/Model") {
            model.set("dead", &true.to_variant());
            model.set_process_mode(ProcessMode::ALWAYS);
            dissolve(&parts.body, &model);
            drop_weapon(&parts.body, &model, weapon);
        }
        if !player {
            pay(parts, &archetype);
            remove_corpse(parts);
        }
    }
}

fn meshes(under: &Gd<Node>) -> impl Iterator<Item = Gd<MeshInstance3D>> {
    let found = under
        .find_children_ex("*")
        .type_("MeshInstance3D")
        .owned(false)
        .done();
    let found: Vec<Gd<Node>> = found.iter_shared().collect();
    found
        .into_iter()
        .filter_map(|node| node.try_cast::<MeshInstance3D>().ok())
}

/// The material of the scene [`DISSOLVE`].
fn template() -> Option<Gd<ShaderMaterial>> {
    let scene = try_load::<PackedScene>(DISSOLVE).ok()?;
    let holder = scene.try_instantiate_as::<MeshInstance3D>()?;
    let material = holder.get_material_override();
    holder.free();
    material?.try_cast::<ShaderMaterial>().ok()
}

/// Every surface of the body takes the dissolving material, with its own colour
/// and picture, and is eaten away in `DissolveSeconds`.
fn dissolve(body: &Gd<CharacterBody3D>, model: &Gd<Node>) {
    let Some(seconds) = data::constant("DissolveSeconds") else {
        return;
    };
    let Some(template) = template() else {
        godot_error!("combat: {DISSOLVE} holds no shader material");
        return;
    };
    let mut body = body.clone();
    for mut mesh in meshes(model) {
        for surface in 0..mesh.get_surface_override_material_count() {
            let Some(own) = mesh
                .get_active_material(surface)
                .and_then(|material| material.try_cast::<BaseMaterial3D>().ok())
            else {
                continue;
            };
            let mut material = template.duplicate_resource();
            material.set_shader_parameter("tint", &own.get_albedo().to_variant());
            if let Some(picture) = own.get_texture(TextureParam::ALBEDO) {
                material.set_shader_parameter("albedo_tex", &picture.to_variant());
            }
            mesh.set_surface_override_material(surface, &material);
            let mut tween = body.create_tween();
            tween.set_pause_mode(TweenPauseMode::PROCESS);
            let end = 1.0.to_variant();
            tween.tween_property(&material, "shader_parameter/dissolve", &end, seconds);
        }
    }
}

/// What the model holds in its node `Weapon` leaves the hand and falls. It goes
/// with the body.
fn drop_weapon(body: &Gd<CharacterBody3D>, model: &Gd<Node>, velocity: Vector3) {
    let Some(holder) = model.get_node_or_null("Weapon") else {
        return;
    };
    for mut mesh in meshes(&holder) {
        let pose = mesh.get_global_transform();
        let resting = Transform3D::new(pose.basis.orthonormalized(), pose.origin);
        let bounds = mesh.get_aabb();
        let mut size = BoxShape3D::new_gd();
        size.set_size(bounds.size * pose.basis.get_scale());
        let mut shape = CollisionShape3D::new_alloc();
        shape.set_shape(&size);
        shape.set_position(resting.affine_inverse() * (pose * bounds.center()));
        let mut weapon = RigidBody3D::new_alloc();
        weapon.set_as_top_level(true);
        weapon.set_collision_layer(0);
        weapon.set_collision_mask(FLOOR_MASK);
        weapon.set_transform(resting);
        weapon.set_linear_velocity(velocity);
        weapon.add_child(&shape);
        // A death can be told while physics answers a contact.
        let mut held = body.clone().upcast::<Node>();
        held.call_deferred("add_child", &[weapon.to_variant()]);
        mesh.call_deferred("reparent", &[weapon.to_variant()]);
    }
}

/// Tells the session which enemy fell, at the level it had.
fn pay(parts: &Parts, archetype: &GString) {
    let level = parts.asc.attribute("Level");
    let mut session = parts.session.clone();
    let args = [archetype.to_variant(), level.to_variant()];
    if let Err(error) = session.try_call("actor_fell", &args) {
        godot_error!("combat: the session did not take a death: {error}");
    }
}

/// The body of an enemy stays `CorpseSeconds`, then goes.
fn remove_corpse(parts: &Parts) {
    let Some(seconds) = data::constant("CorpseSeconds") else {
        return;
    };
    let mut timer = parts
        .body
        .get_tree()
        .create_timer_ex(seconds)
        .process_always(false)
        .done();
    timer.connect("timeout", &parts.body.callable("queue_free"));
}
