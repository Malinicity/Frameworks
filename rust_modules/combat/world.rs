//! What the adapters measure in the running scene: the other actors, walls and
//! navigable floor. A physics layer is asked for by the name the project gives
//! it; its bit is not written here.

use godot::classes::{
    CapsuleShape3D, CharacterBody3D, CollisionShape3D, NavigationServer3D,
    PhysicsRayQueryParameters3D, ProjectSettings, World3D,
};
use godot::global::godot_error;
use godot::prelude::*;

use super::asc::Asc;
use crate::modules::domain_ids::{ActorId, ActorRef};
use crate::modules::targeting::Vec3;

pub const ACTORS: &str = "combat_actors";

/// The bit of the 3D physics layer the project names `name`.
pub fn layer(name: &str) -> u32 {
    let settings = ProjectSettings::singleton();
    let found = (1..=32_u32).find(|number| {
        let key = "layer_names/3d_physics/layer_".to_string() + &number.to_string();
        settings.get_setting(&key).to_string() == name
    });
    if found.is_none() {
        godot_error!("combat: no physics layer is named {name}");
    }
    found.map_or(0, |number| 1 << (number - 1))
}

pub fn plain(point: Vector3) -> Vec3 {
    Vec3::new(point.x, point.y, point.z)
}

pub fn engine(point: Vec3) -> Vector3 {
    Vector3::new(point.x, point.y, point.z)
}

pub fn actor_ref(body: &Gd<CharacterBody3D>) -> ActorRef {
    ActorRef {
        id: ActorId(body.instance_id().to_i64() as u64),
        generation: 0,
    }
}

#[derive(Clone)]
pub struct Other {
    pub body: Gd<CharacterBody3D>,
    pub asc: Asc,
}

impl Other {
    pub fn of(body: Gd<CharacterBody3D>) -> Option<Self> {
        let asc = Asc(body.get_node_or_null("ASC")?);
        Some(Self { body, asc })
    }

    pub fn position(&self) -> Vector3 {
        self.body.get_global_position()
    }

    pub fn alive(&self) -> bool {
        self.body.is_inside_tree() && !self.asc.has_tag("State.Dead")
    }

    pub fn player_side(&self) -> bool {
        self.asc.has_tag("Faction.Player")
    }

    /// From the feet of the body to the middle of its capsule.
    pub fn lift(&self) -> Vector3 {
        match self.body.try_get_node_as::<CollisionShape3D>("Shape") {
            Some(shape) => Vector3::new(0.0, shape.get_position().y, 0.0),
            None => {
                godot_error!("combat: an actor has no capsule Shape");
                Vector3::ZERO
            }
        }
    }

    /// The middle of the body, for sight and aim.
    pub fn middle(&self) -> Vector3 {
        self.position() + self.lift()
    }

    /// The radius of the one capsule of the body, which its actor scene owns.
    pub fn radius(&self) -> f32 {
        let capsule = self
            .body
            .try_get_node_as::<CollisionShape3D>("Shape")
            .and_then(|shape| shape.get_shape())
            .and_then(|shape| shape.try_cast::<CapsuleShape3D>().ok());
        match capsule {
            Some(capsule) => capsule.get_radius(),
            None => {
                godot_error!("combat: an actor has no capsule Shape");
                0.0
            }
        }
    }
}

/// Every living actor of the scene.
pub fn actors(from: &Gd<Node>) -> Vec<Other> {
    from.get_tree()
        .get_nodes_in_group(ACTORS)
        .iter_shared()
        .filter_map(|node| node.try_cast::<CharacterBody3D>().ok())
        .filter_map(Other::of)
        .filter(Other::alive)
        .collect()
}

/// Where a ray from `from` to `to` first meets something of `mask`.
pub fn ray(world: &mut Gd<World3D>, from: Vector3, to: Vector3, mask: u32) -> Option<VarDictionary> {
    let mut space = world.get_direct_space_state()?;
    let mut query = PhysicsRayQueryParameters3D::create(from, to)?;
    query.set_collision_mask(mask);
    let answer = space.intersect_ray(&query);
    (!answer.is_empty()).then_some(answer)
}

/// Line of sight: no wall between two points at the height of the bodies.
pub fn sees(world: &mut Gd<World3D>, from: Vector3, to: Vector3) -> bool {
    ray(world, from, to, layer("World")).is_none()
}

pub fn navigable(world: &Gd<World3D>, point: Vector3) -> bool {
    let map = world.get_navigation_map();
    let near = NavigationServer3D::singleton().map_get_closest_point(map, point);
    let offset = near - point;
    let flat = Vector3::new(offset.x, 0.0, offset.z).length();
    super::data::combat_rule().is_some_and(|rule| f64::from(flat) <= rule.ground_slack)
}
