//! What a released action leaves in the world, run by the engine: a bolt is an
//! area of its projectile layer that sweeps a shape cast, ring orbs follow a
//! tween, and areas and melee blows are shape queries on the layer of the other
//! side. The ability graph says when; nothing here keeps a clock.

use godot::classes::timer::TimerProcessCallback;
use godot::classes::tween::TweenProcessMode;
use godot::classes::{
    Area3D, CharacterBody3D, CollisionShape3D, IArea3D, Node3D, PackedScene,
    PhysicsShapeQueryParameters3D, ShapeCast3D, SphereShape3D, Timer, World3D,
};
use godot::prelude::*;

use super::damage::Blow;
use super::world::{self, Other};

mod ring;
pub mod spells;

use ring::RingStrike;

/// The presentation scenes of an actor's actions.
#[derive(Clone, Default)]
pub struct Looks {
    pub bolt: Option<Gd<PackedScene>>,
    pub orb: Option<Gd<PackedScene>>,
    pub impact: Option<Gd<PackedScene>>,
}

/// Where a released action is aimed.
#[derive(Clone)]
pub struct Aim {
    pub from: Vector3,
    pub forward: Vector3,
    pub target: Option<Gd<CharacterBody3D>>,
    pub point: Vector3,
}

/// The group of everything an actor released: its death removes it.
pub fn released_group(source: &Gd<CharacterBody3D>) -> StringName {
    let name = source.instance_id().to_i64().to_string();
    StringName::from(&("released:".to_string() + &name))
}

/// The group of what ends with the ability that made it: a spell's aim and channel.
pub fn cast_group(source: &Gd<CharacterBody3D>) -> StringName {
    let name = source.instance_id().to_i64().to_string();
    StringName::from(&("cast:".to_string() + &name))
}

/// The layer an attack of `source` looks for, and the one its projectiles are on.
fn layers(source: &Other) -> (u32, u32) {
    if source.player_side() {
        (world::layer("Enemy"), world::layer("PlayerProjectile"))
    } else {
        (world::layer("Player"), world::layer("EnemyProjectile"))
    }
}

fn show(scene: &Option<Gd<PackedScene>>, under: &Gd<Node>, at: Vector3) -> Option<Gd<Node3D>> {
    let mut node = scene.as_ref()?.try_instantiate_as::<Node3D>()?;
    let mut under = under.clone();
    under.add_child(&node);
    node.set_global_position(at);
    Some(node)
}

fn sphere(radius: f64) -> Gd<SphereShape3D> {
    let mut shape = SphereShape3D::new_gd();
    shape.set_radius(radius as f32);
    shape
}

/// The living actors of `mask` whose body a sphere at `at` touches.
fn touching(world: &mut Gd<World3D>, at: Vector3, radius: f64, mask: u32) -> Vec<Other> {
    let Some(mut space) = world.get_direct_space_state() else {
        return Vec::new();
    };
    let mut query = PhysicsShapeQueryParameters3D::new_gd();
    query.set_shape(&sphere(radius));
    query.set_transform(Transform3D::new(Basis::IDENTITY, at));
    query.set_collision_mask(mask);
    space
        .intersect_shape(&query)
        .iter_shared()
        .filter_map(|hit| hit.get("collider")?.try_to::<Gd<CharacterBody3D>>().ok())
        .filter_map(Other::of)
        .filter(Other::alive)
        .collect()
}

/// What happens at the moment the graph says to act.
pub fn release(
    blow: Blow,
    looks: &Looks,
    under: &Gd<Node>,
    aim: Aim,
    spell: Option<crate::data::SpellRow>,
) {
    let row = &blow.motion.row;
    if row.speed > 0.0 && row.expand_time <= 0.0 {
        bolts(&blow, looks, under, &aim, spell);
    } else if row.expand_time > 0.0 {
        ring(blow, looks, under, &aim);
    } else {
        near(blow.by_hand(), &aim);
    }
}

fn bolts(
    blow: &Blow,
    looks: &Looks,
    under: &Gd<Node>,
    aim: &Aim,
    spell: Option<crate::data::SpellRow>,
) {
    let row = &blow.motion.row;
    let spread = blow.motion.spread_degrees() as f32;
    let count = blow.motion.count().max(1);
    let (mask, layer) = layers(&blow.source);
    let life = row.lifetime.max(row.range / row.speed);
    let start = spells::staff_tip(&blow.source);
    let spell = spell.filter(|found| found.homing_acceleration_max > 0.0);
    // A homing bolt leaves toward its goal, down from the staff to it.
    let forward = if spell.is_some() {
        let goal = aim
            .target
            .clone()
            .and_then(Other::of)
            .map_or(aim.point, |other| other.middle());
        (goal - start).try_normalized().unwrap_or(aim.forward)
    } else if row.launch_pitch_degrees > 0.0 {
        // A thrown thing leaves at its pitch, whatever the height of its aim.
        let pitch = row.launch_pitch_degrees.to_radians() as f32;
        let flat = Vector3::new(aim.forward.x, 0.0, aim.forward.z)
            .try_normalized()
            .unwrap_or(aim.forward);
        flat * pitch.cos() + Vector3::UP * pitch.sin()
    } else {
        aim.forward
    };
    for index in 0..count {
        // Spread the bolts evenly from -spread to +spread.
        let step = if count > 1 {
            spread * (2.0 * index as f32 / (count - 1) as f32 - 1.0)
        } else {
            0.0
        };
        let shape = sphere(row.sweep_radius);
        let mut body = CollisionShape3D::new_alloc();
        body.set_shape(&shape);
        let mut sweep = ShapeCast3D::new_alloc();
        sweep.set_shape(&shape);
        sweep.set_enabled(false);
        sweep.set_collision_mask(world::layer("World") | mask);
        let mut timer = Timer::new_alloc();
        timer.set_wait_time(life);
        timer.set_one_shot(true);
        timer.set_autostart(true);
        timer.set_timer_process_callback(TimerProcessCallback::PHYSICS);
        let mut bolt = BoltStrike::new_alloc();
        bolt.set_collision_layer(layer);
        bolt.set_collision_mask(0);
        bolt.set_monitoring(false);
        bolt.add_child(&body);
        bolt.add_child(&sweep);
        bolt.add_child(&timer);
        {
            let mut held = bolt.bind_mut();
            held.blow = Some(blow.clone());
            held.heading = forward.rotated(Vector3::UP, step.to_radians());
            held.homing = aim.target.clone();
            // A spell pulls at the enemy clicked, else down to the point clicked.
            held.goal = aim.point;
            held.pull = spell.as_ref().map_or(0.0, |found| {
                godot::global::randf_range(
                    found.homing_acceleration_min,
                    found.homing_acceleration_max,
                )
            });
            // Each bolt is an impact of its own.
            held.strike = index as u16;
            held.sweep = Some(sweep);
            held.impact = looks.impact.clone();
            held.unarmed = row.collision_delay;
        }
        timer.connect("timeout", &bolt.callable("end"));
        bolt.add_to_group(&released_group(&blow.source.body));
        let mut parent = under.clone();
        parent.add_child(&bolt);
        bolt.set_global_position(start);
        let shown = show(&looks.bolt, &bolt.clone().upcast(), start);
        match shown {
            None if looks.bolt.is_some() => {
                godot::global::godot_error!("combat: the bolt scene could not be shown");
            }
            Some(visual) if row.spin_degrees_per_second > 0.0 => {
                // Each throw draws its own rate on each axis.
                let limit = row.spin_degrees_per_second.to_radians();
                let draw = || godot::global::randf_range(-limit, limit) as f32;
                let rate = Vector3::new(draw(), draw(), draw());
                // Only the thing turns: a trail beside it in the scene does not.
                let turned = visual.try_get_node_as::<Node3D>("Spun");
                bolt.bind_mut().spun = Some((turned.unwrap_or(visual), rate));
            }
            _ => {}
        }
    }
}

fn ring(blow: Blow, looks: &Looks, under: &Gd<Node>, aim: &Aim) {
    let (expand, back) = (blow.motion.row.expand_time, blow.motion.row.return_time);
    let radius = blow.motion.radius();
    let count = blow.motion.count().max(1);
    let center = aim.from + blow.source.lift();
    let source = blow.source.body.clone();
    let bursting = blow
        .motion
        .spell
        .as_ref()
        .filter(|found| found.burst_distance > 0.0)
        .map(|found| {
            let mut burst = blow.clone();
            let row = &mut burst.motion.row;
            row.radius = vec![found.outer_radius];
            row.death_impulse = found.burst_death_impulse;
            row.knockback_speed = found.burst_knockback_speed;
            // An explosion always throws what it leaves alive.
            row.knockback_chance = 100.0;
            (burst, found.burst_distance)
        });
    let mut node = RingStrike::new_alloc();
    // As Unreal's fireballs, the orbs outlive the cast: its end frees no ring.
    node.add_to_group(&released_group(&source));
    let mut parent = under.clone();
    parent.add_child(&node);
    node.set_global_position(center);
    let inside = node.clone().upcast::<Node>();
    let orbs = (0..count)
        .map(|_| show(&looks.orb, &inside, center))
        .collect();
    {
        let mut held = node.bind_mut();
        held.orbs = orbs;
        held.blow = Some(blow);
        held.bursting = bursting;
    }
    let mut tween = node.create_tween();
    tween.set_process_mode(TweenProcessMode::PHYSICS);
    tween.tween_property(&node, "reach", &radius.to_variant(), expand);
    tween.tween_callback(&node.callable("turn"));
    tween.tween_property(&node, "reach", &0.0.to_variant(), back);
    // It bursts where it comes back to.
    node.bind_mut().burst = looks.impact.clone();    tween.tween_callback(&node.callable("finish"));
}

/// The damage of a circle around `at`, falling off from its centre; `strike`
/// tells apart the circles of one action.
fn strike_area(blow: &mut Blow, at: Vector3, strike: u16) {
    let outer = blow.motion.radius();
    let lift = blow.source.lift();
    let (mask, _) = layers(&blow.source);
    let Some(mut space) = blow.source.body.get_world_3d() else {
        return;
    };
    for other in touching(&mut space, at + lift, outer, mask) {
        // `DamageExecution` lets the damage fall off with this.
        let distance = f64::from((other.position() - at).length());
        if distance < outer && world::sees(&mut space, at + lift, other.middle()) {
            blow.land(&other, strike, Some(distance), 1.0);
        }
    }
}

/// A blow at once, on the named target in range.
fn near(mut blow: Blow, aim: &Aim) {
    // A missing row is told by the read, and nothing is hit.
    let Some(rule) = super::data::combat_rule() else {
        return;
    };
    let reach = blow.motion.row.range + rule.melee_reach_slack;
    let (mask, _) = layers(&blow.source);
    let Some(mut space) = blow.source.body.get_world_3d() else {
        return;
    };
    let target = aim.target.as_ref().map(|body| body.instance_id());
    for other in touching(&mut space, aim.from + blow.source.lift(), reach, mask) {
        let offset = other.position() - aim.from;
        if f64::from(offset.length()) <= reach && Some(other.body.instance_id()) == target {
            blow.land(&other, 0, None, 1.0);
        }
    }
}

/// A projectile in flight. It lives until it meets something or its timer ends.
#[derive(GodotClass)]
#[class(init, base=Area3D)]
pub struct BoltStrike {
    blow: Option<Blow>,
    heading: Vector3,
    homing: Option<Gd<CharacterBody3D>>,
    /// The point a bolt with a pull goes to without an enemy, and the pull.
    goal: Vector3,
    pull: f64,
    strike: u16,
    sweep: Option<Gd<ShapeCast3D>>,
    impact: Option<Gd<PackedScene>>,
    /// Seconds it still passes through everything, as Unreal's rock does at first.
    unarmed: f64,
    /// What tumbles, and its rate in radians a second.
    spun: Option<(Gd<Node3D>, Vector3)>,
    base: Base<Area3D>,
}

#[godot_api]
impl IArea3D for BoltStrike {
    fn physics_process(&mut self, delta: f64) {
        if let Some((node, rate)) = self.spun.as_mut() {
            let turn = Basis::from_euler(EulerOrder::YXZ, *rate * delta as f32);
            let basis = node.get_basis() * turn;
            node.set_basis(basis);
        }
        if self.blow.is_some() && !self.fly(delta) {
            self.end();
        }
    }
}

#[godot_api]
impl BoltStrike {
    #[func]
    fn end(&mut self) {
        if self.blow.take().is_none() {
            return;
        }
        let at = self.base().get_global_position();
        if let Some(under) = self.base().get_parent() {
            show(&self.impact, &under, at);
        }
        self.base_mut().queue_free();
    }

    /// Sweeps from where it is to where it goes. False when it is over.
    fn fly(&mut self, delta: f64) -> bool {
        let at = self.base().get_global_position();
        let (Some(blow), Some(sweep)) = (self.blow.as_mut(), self.sweep.as_mut()) else {
            return false;
        };
        if !blow.source.body.is_instance_valid() {
            return false;
        }
        let turn = (blow.motion.row.homing_degrees_per_second * delta) as f32;
        let wanted = self
            .homing
            .as_ref()
            .filter(|body| body.is_instance_valid())
            .and_then(|body| Other::of(body.clone()))
            .filter(Other::alive);
        if self.pull > 0.0 {
            let speed = blow.motion.row.speed;
            // With no enemy it bursts on the point, and never circles it.
            let reach = speed * delta + blow.motion.row.sweep_radius;
            if wanted.is_none() && f64::from((self.goal - at).length()) <= reach {
                return false;
            }
            let goal = wanted.as_ref().map_or(self.goal, Other::middle);
            let toward = (goal - at).normalized();
            self.heading = spells::pull(self.heading, toward, speed, self.pull, delta);
        } else if turn > 0.0
            && let Some(target) = wanted
        {
            let toward = (target.middle() - at).normalized();
            let angle = self.heading.angle_to(toward);
            if angle > 0.001 {
                let share = (turn.to_radians() / angle).min(1.0);
                self.heading = self.heading.slerp(toward, share).normalized();
            }
        }
        let speed = blow.motion.row.speed;
        let gravity = blow.motion.row.gravity_scale;
        if gravity > 0.0 {
            // The heading is the velocity over the speed, so gravity bends it.
            let fall = blow.source.body.get_gravity() * (gravity * delta / speed) as f32;
            self.heading += fall;
        }
        let step = self.heading * (speed * delta) as f32;
        if self.unarmed > 0.0 {
            self.unarmed -= delta;
            self.base_mut().set_global_position(at + step);
            return true;
        }
        sweep.set_target_position(step);
        sweep.force_shapecast_update();
        let mut struck = None;
        for index in 0..sweep.get_collision_count() {
            let body = sweep
                .get_collider(index)
                .and_then(|found| found.try_cast::<CharacterBody3D>().ok());
            // A wall wins a tie.
            let Some(body) = body else {
                return false;
            };
            if struck.is_none() {
                struck = Other::of(body);
            }
        }
        match struck {
            Some(other) => {
                blow.land(&other, self.strike, None, 1.0);
                false
            }
            None => {
                self.base_mut().set_global_position(at + step);
                true
            }
        }
    }
}
