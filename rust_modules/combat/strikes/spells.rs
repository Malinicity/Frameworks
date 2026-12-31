//! What the player's spells show and strike, by the `Spell` row: homing bolts,
//! the held beam, the shards at the confirmed point, the returning fire balls
//! and the passive auras. The ability graph says when; no clock is kept here.

use godot::classes::input::MouseMode;
use godot::classes::{
    Camera3D, CharacterBody3D, INode3D, Input, MeshInstance3D, Node3D, PackedScene,
};
use godot::prelude::*;

use super::super::actor::CombatActor;
use super::super::damage::Blow;
use super::super::data::Motion;
use super::super::world::{self, Other};
use super::{Looks, cast_group, layers, show, touching};
use crate::data::{SpellRow, Targeting};

/// The inputs that cast; a channel holds while the one that started it is down.
const CAST_ACTIONS: [&str; 6] = [
    "slot_1",
    "slot_2",
    "slot_3",
    "slot_4",
    "primary_click",
    "secondary_click",
];

/// The presentation scenes of the player's spells, held by the player's bolt
/// scene. The `ShardPoints` child gives the ground points of the shards.
#[derive(GodotClass)]
#[class(init, base=Node3D)]
pub struct SpellKit {
    #[export]
    beam: Option<Gd<PackedScene>>,
    #[export]
    shards: Option<Gd<PackedScene>>,
    #[export]
    circle: Option<Gd<PackedScene>>,
    #[export]
    auras: Option<Gd<PackedScene>>,
    base: Base<Node3D>,
}

#[derive(Default)]
struct Kit {
    beam: Option<Gd<PackedScene>>,
    shards: Option<Gd<PackedScene>>,
    circle: Option<Gd<PackedScene>>,
    auras: Option<Gd<PackedScene>>,
    points: Vec<Vector3>,
}

fn kit(looks: &Looks) -> Kit {
    let Some(mut node) = looks
        .bolt
        .as_ref()
        .and_then(|scene| scene.try_instantiate_as::<SpellKit>())
    else {
        return Kit::default();
    };
    let points = node
        .get_node_or_null("ShardPoints")
        .map_or_else(Vec::new, |held| {
            held.get_children()
                .iter_shared()
                .filter_map(|child| child.try_cast::<Node3D>().ok())
                .map(|marker| marker.get_position())
                .collect()
        });
    let found = {
        let held = node.bind();
        Kit {
            beam: held.beam.clone(),
            shards: held.shards.clone(),
            circle: held.circle.clone(),
            auras: held.auras.clone(),
            points,
        }
    };
    node.queue_free();
    found
}

/// The spell row of `name`, when the name is a spell of the player.
pub fn spell(name: &str) -> Option<SpellRow> {
    crate::data::spell::row(name)
}

/// The damage of a spell at a level, by its curve.
fn damage(row: &SpellRow, level: u8) -> f64 {
    crate::data::curve::row(&row.damage_curve).map_or(0.0, |curve| {
        curve
            .values
            .get(usize::from(level))
            .or_else(|| curve.values.last())
            .map_or(0.0, |value| *value)
    })
}

/// A spell as an action a `Blow` carries. `Basic` only lends the shape of the
/// row: every field a strike reads is set from the spell.
pub fn motion(name: &str, level: u8) -> Option<Motion> {
    let found = spell(name)?;
    let mut motion = Motion::new("Basic", 1)?;
    let row = &mut motion.row;
    row.targeting = if found.speed > 0.0 && found.distance <= 0.0 || found.tick_seconds > 0.0 {
        Targeting::Direction
    } else {
        Targeting::Self_
    };
    row.power = vec![damage(&found, level)];
    row.damage_type = found.damage_type;
    row.damage_curve = Default::default();
    row.debuff_chance = found.debuff_chance;
    row.debuff_damage = found.debuff_damage;
    row.debuff_duration = found.debuff_duration;
    row.death_impulse = found.death_impulse;
    row.knockback_chance = found.knockback_chance;
    row.knockback_speed = found.knockback_speed;
    row.strength_scale = 0.0;
    row.intelligence_scale = 0.0;
    row.range = 0.0;
    row.radius = vec![if found.distance > 0.0 {
        found.distance
    } else {
        found.outer_radius
    }];
    row.inner_radius_ratio = if found.outer_radius > 0.0 {
        found.inner_radius / found.outer_radius
    } else {
        0.0
    };
    row.speed = found.speed;
    row.lifetime = found.lifetime;
    row.sweep_radius = found.hit_radius;
    // A fan of `spread` degrees: the bolts go half to each side.
    row.spread_degrees = vec![found.spread_degrees * 0.5];
    row.homing_degrees_per_second = 0.0;
    // The blast goes out this long and comes back as long.
    row.expand_time = if found.distance > 0.0 && found.speed > 0.0 {
        found.distance / found.speed
    } else {
        0.0
    };
    row.return_time = row.expand_time;
    row.count = vec![if found.distance > 0.0 {
        found.count
    } else {
        found.count.min(i64::from(level))
    }];
    motion.spell = Some(found);
    Some(motion)
}

/// Whether a spell holds the caster where it casts.
pub fn roots(name: &str) -> bool {
    spell(name).is_some_and(|row| row.tick_seconds > 0.0 || row.step_seconds > 0.0)
}

/// The heading of a homing bolt: its velocity pulled at the goal.
pub fn pull(heading: Vector3, toward: Vector3, speed: f64, acceleration: f64, delta: f64) -> Vector3 {
    (heading * speed as f32 + toward * (acceleration * delta) as f32).normalized()
}

/// The point of the floor under the cursor, level with the feet past its edges.
fn cursor(body: &Gd<CharacterBody3D>) -> Vector3 {
    let feet = body.get_global_position();
    let Some(viewport) = body.get_viewport() else {
        return feet;
    };
    let camera: Option<Gd<Camera3D>> = viewport.get_camera_3d();
    let (Some(camera), Some(mut space)) = (camera, body.get_world_3d()) else {
        return feet;
    };
    let mouse = viewport.get_mouse_position();
    let from = camera.project_ray_origin(mouse);
    let normal = camera.project_ray_normal(mouse);
    let to = from + normal * camera.get_far();
    let under = world::ray(&mut space, from, to, world::layer("World"))
        .and_then(|hit| hit.get("position")?.try_to::<Vector3>().ok())
        .or_else(|| Plane::new(Vector3::UP, feet.y).intersect_ray(from, normal));
    let Some(point) = under else {
        return feet;
    };
    point
}

/// The end of the staff, where the beam and the bolts start; the middle
/// without a staff.
pub(super) fn staff_tip(source: &Other) -> Vector3 {
    let Some(mesh) = source
        .body
        .try_get_node_as::<MeshInstance3D>("Visual/Model/Staff/Model/Mesh")
    else {
        return source.middle();
    };
    let bounds = mesh.get_aabb();
    let center = bounds.position + bounds.size * 0.5;
    let size = bounds.size;
    let axis = if size.x >= size.y && size.x >= size.z {
        Vector3::new(size.x, 0.0, 0.0)
    } else if size.y >= size.z {
        Vector3::new(0.0, size.y, 0.0)
    } else {
        Vector3::new(0.0, 0.0, size.z)
    };
    // The end farther from the hand, which holds the origin.
    let (a, b) = (center + axis * 0.5, center - axis * 0.5);
    let end = if a.length() >= b.length() { a } else { b };
    mesh.get_global_transform() * end
}

fn stretch(beam: &mut Gd<Node3D>, from: Vector3, to: Vector3) {
    let length = (to - from).length();
    if length > 0.01 {
        beam.look_at_from_position(from, to);
        beam.set_scale(Vector3::new(1.0, 1.0, length));
    }
}

/// Starts what a spell shows from its activation: the aim or the channel.
pub fn begin(actor: &Gd<CombatActor>, source: &Other, looks: &Looks, under: &Gd<Node>, name: &str) {
    let Some(row) = spell(name) else {
        return;
    };
    let channel = row.tick_seconds > 0.0;
    if !channel && row.step_seconds <= 0.0 {
        return;
    }
    let held = kit(looks);
    let mut node = SpellAim::new_alloc();
    node.add_to_group(&cast_group(&source.body));
    let input = Input::singleton();
    {
        let mut aim = node.bind_mut();
        aim.actor = Some(actor.clone());
        aim.source = Some(source.clone());
        aim.channel = channel;
        aim.held = CAST_ACTIONS
            .iter()
            .copied()
            .filter(|action| input.is_action_pressed(*action))
            .collect();
        aim.beam = held.beam;
        aim.reach = row.chain_radius;
        aim.links = if channel {
            row.count
                .min(i64::from(source.asc.ability_level(name)) - 1)
        } else {
            0
        };
    }
    let mut parent = under.clone();
    parent.add_child(&node);
    if !channel {
        let inside = node.clone().upcast::<Node>();
        let at = cursor(&source.body);
        if let Some(mut circle) = show(&held.circle, &inside, at) {
            circle.set_name("Circle");
            // As Unreal, the circle stands in for the cursor.
            Input::singleton().set_mouse_mode(MouseMode::HIDDEN);
            node.bind_mut().hid_cursor = true;
        }
    }
}

/// The aim of a shard spell until it is confirmed, or the beam of a channel.
#[derive(GodotClass)]
#[class(init, base=Node3D)]
pub struct SpellAim {
    actor: Option<Gd<CombatActor>>,
    source: Option<Other>,
    channel: bool,
    held: Vec<&'static str>,
    beam: Option<Gd<PackedScene>>,
    beams: Vec<Gd<Node3D>>,
    reach: f64,
    links: i64,
    confirmed: bool,
    hid_cursor: bool,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for SpellAim {
    fn physics_process(&mut self, _delta: f64) {
        let Some(source) = self.source.clone() else {
            return;
        };
        if !source.body.is_instance_valid() || self.confirmed {
            return;
        }
        if self.channel {
            self.hold(&source);
        } else {
            self.aim(&source);
        }
    }

    // A cast that is cancelled gives the cursor back too.
    fn exit_tree(&mut self) {
        self.show_cursor();
    }
}

impl SpellAim {
    fn show_cursor(&mut self) {
        if self.hid_cursor {
            self.hid_cursor = false;
            Input::singleton().set_mouse_mode(MouseMode::VISIBLE);
        }
    }

    fn aim(&mut self, source: &Other) {
        let at = cursor(&source.body);
        let circle = self.base().try_get_node_as::<Node3D>("Circle");
        if let Some(mut circle) = circle.clone() {
            circle.set_global_position(at);
        }
        if !Input::singleton().is_action_just_pressed("primary_click") {
            return;
        }
        let Some(mut actor) = self.actor.clone() else {
            return;
        };
        actor.bind_mut().aim_at(at);
        self.confirmed = true;
        self.show_cursor();
        if let Some(mut circle) = circle {
            circle.queue_free();
        }
        let mut asc = source.asc.0.clone();
        if asc.try_call("confirm_input", &[]).is_err() {
            godot::global::godot_error!("combat: the confirmation was not taken");
        }
    }

    /// The first thing on the line from the staff to the cursor, and the enemies
    /// the beam chains to.
    fn targets(&self, source: &Other) -> (Vector3, Vec<Other>) {
        let from = staff_tip(source);
        let mut goal = cursor(&source.body) + source.lift();
        goal.y = from.y;
        let Some(mut space) = source.body.get_world_3d() else {
            return (goal, Vec::new());
        };
        let (mask, _) = layers(source);
        let hit = world::ray(&mut space, from, goal, world::layer("World") | mask);
        let Some(hit) = hit else {
            return (goal, Vec::new());
        };
        let at = hit
            .get("position")
            .and_then(|at| at.try_to::<Vector3>().ok());
        let Some(end) = at else {
            return (goal, Vec::new());
        };
        let primary = hit
            .get("collider")
            .and_then(|body| body.try_to::<Gd<CharacterBody3D>>().ok())
            .and_then(Other::of)
            .filter(Other::alive);
        let Some(primary) = primary else {
            return (end, Vec::new());
        };
        let at = primary.position();
        let mut near = touching(&mut space, primary.middle(), self.reach, mask);
        near.retain(|other| other.body.instance_id() != primary.body.instance_id());
        near.sort_by(|a, b| {
            let (a, b) = ((a.position() - at).length(), (b.position() - at).length());
            a.total_cmp(&b)
        });
        if let Ok(links) = usize::try_from(self.links) {
            near.truncate(links);
        }
        let middle = primary.middle();
        near.insert(0, primary);
        (middle, near)
    }

    fn hold(&mut self, source: &Other) {
        let input = Input::singleton();
        if !self.held.iter().any(|action| input.is_action_pressed(*action)) {
            // Said on each frame: the graph hears it once its shortest time is up.
            source.asc.send_event("Event.Cast.Release");
        }
        let (end, enemies) = self.targets(source);
        if let Some(mut actor) = self.actor.clone() {
            actor.bind_mut().aim_at(end);
        }
        let mut ends = vec![(staff_tip(source), end)];
        ends.extend(enemies.iter().skip(1).map(|other| (end, other.middle())));
        let inside = self.to_gd().upcast::<Node>();
        while self.beams.len() < ends.len() {
            let Some(made) = show(&self.beam, &inside, end) else {
                return;
            };
            self.beams.push(made);
        }
        for (index, beam) in self.beams.iter_mut().enumerate() {
            let found = ends.get(index);
            beam.set_visible(found.is_some());
            if let Some((from, to)) = found {
                stretch(beam, *from, *to);
            }
        }
    }

    /// One tick of damage along the beam.
    pub fn tick(&self, blow: &Blow) {
        let Some(source) = self.source.clone() else {
            return;
        };
        for enemy in self.targets(&source).1 {
            blow.clone().land(&enemy, 0, None, 1.0);
        }
    }
}

/// The channel of an actor, when one runs.
pub fn channel(body: &Gd<CharacterBody3D>) -> Option<Gd<SpellAim>> {
    body.get_tree()
        .get_nodes_in_group(&cast_group(body))
        .iter_shared()
        .filter_map(|node| node.try_cast::<SpellAim>().ok())
        .next()
}

/// The shard number `index`, at its point around `center`.
pub fn shard(mut blow: Blow, looks: &Looks, under: &Gd<Node>, center: Vector3, index: usize) {
    let held = kit(looks);
    let Some(point) = held.points.get(index) else {
        godot::global::godot_error!("combat: the spell kit has no shard point {index}");
        return;
    };
    let at = center + *point;
    if let Some(mut made) = show(&held.shards, under, at) {
        let turn = godot::global::randf_range(0.0, std::f64::consts::TAU) as f32;
        made.set_rotation(Vector3::new(0.0, turn, 0.0));
    }
    super::strike_area(&mut blow, at, 0);
}

mod auras;
pub use auras::wear;
