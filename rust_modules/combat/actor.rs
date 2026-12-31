//! `CombatActor`, the node `Combat` of an actor scene: it sets the actor up from
//! its archetype row and moves its body. Its parent is the `CharacterBody3D`,
//! with siblings `ASC`, `Agent` and `Visual`.

use godot::classes::{
    CharacterBody3D, INode, NavigationAgent3D, Node3D, PackedScene,
};
use godot::global::godot_error;
use godot::prelude::*;

use super::abilities::{self, Running};
use super::asc::Asc;
use super::damage;
use super::data;
use super::ranks;
use super::strikes::{self, Looks};
use super::world::{self, Other};
use crate::data::ArchetypeRow;
use crate::modules::loadout;

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Intent {
    #[default]
    Idle,
    Direction(Vector3),
    Navigate(Vector3),
}

/// The nodes and helpers an actor has once it is set up.
#[derive(Clone)]
pub struct Parts {
    pub body: Gd<CharacterBody3D>,
    pub asc: Asc,
    pub session: Gd<Node>,
    pub level_bonus: f64,
    pace: Pace,
}

/// The movement numbers of the archetype row.
#[derive(Clone, Copy)]
struct Pace {
    /// m/s².
    acceleration: f64,
    braking: f64,
    turn_degrees: f64,
    arrive_distance: f64,
}

/// The bases of the archetype row, as `InitActor` takes them (plan 5.2).
pub fn bases(row: &ArchetypeRow) -> Dictionary<StringName, f64> {
    let mut bases = Dictionary::<StringName, f64>::new();
    for (name, value) in [
        ("Strength", row.strength),
        ("Intelligence", row.intelligence),
        ("Resilience", row.resilience),
        ("Vigor", row.vigor),
        ("ArchetypeHealthBase", row.health_base),
        ("HealthVigorScale", row.health_vigor_scale),
        ("ArchetypeManaBase", row.mana_base),
        ("ManaIntScale", row.mana_int_scale),
        ("MoveSpeed", row.move_speed),
        ("ManaRegen", row.mana_regen),
        ("DamageScale", row.damage_scale),
        ("DamageTakenScale", row.damage_taken_scale),
    ] {
        bases.set(&StringName::from(format!("Caller.Value.{name}").as_str()), value);
    }
    bases
}

/// The bases of an actor at a level, as Unreal by class: an enemy takes its
/// primary attributes from the curves of its class and the base and scale of
/// its vitals from the `Derived` table; the player keeps its row.
pub fn bases_at(
    archetype: &str,
    row: &ArchetypeRow,
    level: f64,
) -> Dictionary<StringName, f64> {
    let mut bases = bases(row);
    let Some(enemy) = data::enemy_of(archetype) else {
        return bases;
    };
    let mut set = |name: &str, value: f64| {
        bases.set(&StringName::from(format!("Caller.Value.{name}").as_str()), value);
    };
    for name in ["Strength", "Intelligence", "Resilience", "Vigor"] {
        let curve = [&enemy.class.to_string(), "_", name].concat();
        match crate::data::curve::row(&curve) {
            Some(row) => {
                let found = row.values.get(level.max(0.0) as usize);
                set(name, found.or_else(|| row.values.last()).map_or(0.0, |v| *v));
            }
            None => godot_error!("combat: Curve has no row {curve}"),
        }
    }
    for (vital, base, scale) in [
        ("MaxHealth", "ArchetypeHealthBase", "HealthVigorScale"),
        ("MaxMana", "ArchetypeManaBase", "ManaIntScale"),
    ] {
        match crate::data::derived::row(vital) {
            Some(row) => {
                set(base, row.enemy_post_add);
                set(scale, row.enemy_coefficient);
            }
            None => godot_error!("combat: Derived has no row {vital}"),
        }
    }
    bases
}

impl Parts {
    pub fn me(&self) -> Other {
        Other {
            body: self.body.clone(),
            asc: self.asc.clone(),
        }
    }
}

/// What a new actor has: every action of its row that it does not learn, and
/// the spells whose row starts it with a rank.
fn grant_new(asc: &Asc, actions: &[String]) {
    for action in actions {
        match crate::data::action_motion::row(action) {
            Some(row) if row.learnable => {
                let rank = row.start_rank as u8;
                if rank > 0 && !ranks::set_rank(asc, action, rank) {
                    godot_error!("combat: {action} was not learned");
                }
            }
            _ => {
                if !asc.grant(action) {
                    godot_error!("combat: {action} was not granted");
                }
            }
        }
    }
}

/// The spells and passives the `Spell` table gives a new player.
fn learn_starting(asc: &Asc) {
    for row in loadout::skills().filter(|row| loadout::start_rank(row) > 0) {
        if !ranks::set_rank(asc, row, loadout::start_rank(row)) {
            godot_error!("combat: {row} was not learned");
        }
    }
}

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct CombatActor {
    /// Row of the `Archetype` table.
    #[export]
    archetype: GString,
    #[export]
    bolt_scene: Option<Gd<PackedScene>>,
    #[export]
    orb_scene: Option<Gd<PackedScene>>,
    #[export]
    impact_scene: Option<Gd<PackedScene>>,
    pub parts: Option<Parts>,
    /// The aim of the ability GAS runs.
    pub running: Option<Running>,
    /// The number of the last activation GAS told of.
    pub activation: i64,
    pub intent: Intent,
    /// The GAS record of a save, put here before the actor becomes ready.
    pub restore: Option<Vec<u8>>,
    /// The velocity of a knockback not yet taken.
    launched: Option<Vector3>,
    /// Whether a knockback still carries the body.
    airborne: bool,
    /// The death impulse of the hit that killed, in m/s.
    pub struck: Vector3,
    /// Whether the dead body fell as a ragdoll.
    fallen: bool,
    base: Base<Node>,
}

#[godot_api]
impl INode for CombatActor {
    fn ready(&mut self) {
        if let Err(why) = self.set_up() {
            godot_error!("combat: actor not set up: {why}");
        }
    }

    fn physics_process(&mut self, delta: f64) {
        let Some(parts) = self.parts.clone() else {
            return;
        };
        if !self.fallen && parts.asc.has_tag("State.Dead") {
            let model = parts.body.get_node_or_null("Visual/Model");
            self.fallen =
                model.is_some_and(|model| crate::modules::presentation::ragdoll::fall(&model, self.struck));
        }
        // The ragdoll is the fallen body: a pending knockback does not move the
        // capsule.
        if self.fallen {
            self.launched = None;
        }
        // `State.Dead` laid the body down.
        if self.launched.is_some() || self.airborne {
            self.fly(&parts, delta);
        } else if !parts.asc.has_tag("State.Dead") {
            self.step_motion(&parts, delta);
        }
        self.drive_visual(&parts);
    }
}

#[godot_api]
impl CombatActor {
    /// For AI and input: cast `action` at an actor or a point.
    #[func]
    pub fn cast(
        &mut self,
        action: GString,
        target: Option<Gd<CharacterBody3D>>,
        point: Vector3,
        force: bool,
    ) -> bool {
        match self.request_cast(&action.to_string(), target, point, force) {
            Ok(()) => true,
            Err(why) => {
                godot::global::godot_print!("combat: {action} refused: {why} ({})", self.who());
                self.tell_refusal(&why);
                false
            }
        }
    }

    /// Whether nothing of this actor is still pending: no cast and no strike.
    #[func]
    pub fn quiet(&self) -> bool {
        self.idle()
            && self.parts.as_ref().is_none_or(|parts| {
                let group = strikes::released_group(&parts.body);
                parts.body.get_tree().get_nodes_in_group(&group).is_empty()
            })
    }

    /// Fill Health and Mana, as resting does.
    #[func]
    pub fn rest(&self) -> bool {
        self.parts
            .as_ref()
            .is_some_and(|parts| parts.asc.apply("RefillVitals"))
    }

    /// The row of the `Archetype` table this actor is.
    #[func]
    pub fn archetype_name(&self) -> GString {
        self.archetype.clone()
    }

    #[func]
    pub fn move_to(&mut self, point: Vector3) {
        self.intent = Intent::Navigate(point);
    }

    #[func]
    pub fn move_toward(&mut self, direction: Vector3) {
        self.intent = if direction.length_squared() > 0.0 {
            Intent::Direction(direction.normalized())
        } else {
            Intent::Idle
        };
    }

    #[func]
    pub fn alive(&self) -> bool {
        self.parts
            .as_ref()
            .is_some_and(|parts| !parts.asc.has_tag("State.Dead"))
    }

    pub fn stunned(&self) -> bool {
        self.parts
            .as_ref()
            .is_some_and(|parts| parts.asc.has_tag("State.Stunned"))
    }
}

impl CombatActor {
    pub fn looks(&self) -> Looks {
        Looks {
            bolt: self.bolt_scene.clone(),
            orb: self.orb_scene.clone(),
            impact: self.impact_scene.clone(),
        }
    }

    fn set_up(&mut self) -> Result<(), &'static str> {
        let node = self.to_gd().upcast::<Node>();
        let mut body = node
            .get_parent()
            .and_then(|parent| parent.try_cast::<CharacterBody3D>().ok())
            .ok_or("the parent is not a CharacterBody3D")?;
        let mut asc_node = body.get_node_or_null("ASC").ok_or("no node ASC")?;
        let session = node
            .get_tree()
            .get_first_node_in_group("session")
            .ok_or("no session")?;
        let archetype = self.archetype.to_string();
        let row = data::archetype(&archetype).ok_or("no archetype row")?;
        let asc = Asc(asc_node.clone());
        let player = archetype == "Player";
        if let Some(record) = self.restore.take() {
            // The record holds bases, effects and grants: nothing is applied again.
            if !asc.load_state(&record) {
                return Err("the saved GAS record was refused");
            }
        } else {
            // The sector sets the level of an enemy after this.
            if !asc.apply_with_values("InitActor", &bases_at(&archetype, &row, 1.0)) {
                return Err("InitActor was refused");
            }
            let faction = if player {
                "PlayerFaction"
            } else {
                "HostileFaction"
            };
            // The faction goes first: the derived values differ for enemies.
            for effect in [faction, "DerivedStats", "ManaRegen", "RefillVitals"] {
                if !asc.apply(effect) {
                    godot_error!("combat: {effect} was refused");
                }
            }
            grant_new(&asc, &row.actions);
            // Before the first save: a slot names these spells.
            if player {
                learn_starting(&asc);
            }
        }
        // Ability graphs read their owner's `Enemy` row. The name is not saved.
        if let Some(name) = data::enemy_name_of(&archetype) {
            asc_node.set("row_name", &name.to_variant());
        }
        abilities::listen(&mut asc_node, &self.to_gd());
        damage::watch_ticks(&asc, &body, &session);
        body.add_to_group(world::ACTORS);
        godot::global::godot_print!(
            "combat: {archetype} ready, health {:.1}, mana {:.1}, speed {:.1}",
            asc.attribute("Health"),
            asc.attribute("Mana"),
            asc.attribute("MoveSpeed")
        );
        self.parts = Some(Parts {
            body,
            asc,
            session,
            level_bonus: row.power_bonus_per_level,
            pace: Pace {
                acceleration: row.acceleration,
                braking: row.braking,
                turn_degrees: row.turn_degrees,
                arrive_distance: row.arrive_distance,
            },
        });
        Ok(())
    }

    /// The values the animation machine of the visual reads (plan 6.4).
    fn drive_visual(&self, parts: &Parts) {
        let Some(mut model) = parts.body.get_node_or_null("Visual/Model") else {
            return;
        };
        let velocity = parts.body.get_velocity();
        let speed = f64::from(velocity.x.hypot(velocity.z));
        model.set("speed", &speed.to_variant());
        // The spell is said first, so the cast it starts can choose its clip.
        model.set("spell", &self.casting().to_variant());
        model.set("cast", &(!self.idle()).to_variant());
        for (name, tag) in [
            ("stunned", "State.Stunned"),
            ("hit", "State.HitReact"),
            ("dead", "State.Dead"),
        ] {
            model.set(name, &parts.asc.has_tag(tag).to_variant());
        }
    }

    /// The actor and its mana now, which the log says of every step of a cast.
    pub(super) fn who(&self) -> String {
        match self.parts.as_ref() {
            Some(parts) => format!(
                "{}, mana {:.1}",
                parts.body.get_name(),
                parts.asc.attribute("Mana")
            ),
            None => String::new(),
        }
    }

    /// Why a cast of the player was refused, for the HUD.
    fn tell_refusal(&self, why: &str) {
        let Some(parts) = self.parts.as_ref() else {
            return;
        };
        if !parts.asc.has_tag("Faction.Player") || matches!(why, "busy" | "interrupted" | "dead") {
            return;
        }
        let key = match why {
            abilities::ON_COOLDOWN => "FEEDBACK_COOLDOWN",
            abilities::UNPAID => "FEEDBACK_NO_MANA",
            _ => "FEEDBACK_INVALID_TARGET",
        };
        let mut session = parts.session.clone();
        if session
            .try_call("report_refusal", &[GString::from(key).to_variant()])
            .is_err()
        {
            godot_error!("combat: the session did not take a refusal");
        }
    }

    /// Throws the body, as Unreal's `LaunchCharacter`: the velocity replaces
    /// what it had.
    pub fn launch(&mut self, velocity: Vector3) {
        if velocity != Vector3::ZERO {
            self.launched = Some(velocity);
        }
    }

    /// A launched body keeps its speed and falls until it lands.
    fn fly(&mut self, parts: &Parts, delta: f64) {
        let mut body = parts.body.clone();
        let velocity = match self.launched.take() {
            Some(velocity) => velocity,
            None => body.get_velocity() + body.get_gravity() * delta as f32,
        };
        body.set_velocity(velocity);
        body.move_and_slide();
        self.airborne = velocity.y > 0.0 || !body.is_on_floor();
        if !self.airborne {
            body.set_velocity(Vector3::ZERO);
        }
    }

    fn step_motion(&mut self, parts: &Parts, delta: f64) {
        let mut body = parts.body.clone();
        let locked = parts.asc.has_tag("State.Stunned") || parts.asc.has_tag("State.HitReact");
        let mut heading = Vector3::ZERO;
        match self.intent {
            Intent::Idle => {}
            Intent::Direction(direction) => heading = direction,
            Intent::Navigate(point) => {
                let agent = body.try_get_node_as::<NavigationAgent3D>("Agent");
                let mut flat = point - body.get_global_position();
                flat.y = 0.0;
                match agent {
                    Some(mut agent) if flat.length() > parts.pace.arrive_distance as f32 => {
                        if agent.get_target_position() != point {
                            agent.set_target_position(point);
                        }
                        let mut next = agent.get_next_path_position() - body.get_global_position();
                        next.y = 0.0;
                        if agent.is_navigation_finished() || next.length() < 0.01 {
                            self.intent = Intent::Idle;
                        } else {
                            heading = next.normalized();
                        }
                    }
                    _ => self.intent = Intent::Idle,
                }
            }
        }
        // A ring or an area holds the actor; any other graph hears that it moved.
        if heading != Vector3::ZERO
            && !locked
            && let Some(running) = self.running.as_ref()
        {
            if running.rooted() {
                heading = Vector3::ZERO;
            } else {
                parts.asc.send_event("Event.Cast.Moved");
            }
        }
        if locked {
            heading = Vector3::ZERO;
        }
        let speed = parts.asc.attribute("MoveSpeed") as f32;
        let wanted = heading * speed;
        let velocity = body.get_velocity();
        let flat = Vector3::new(velocity.x, 0.0, velocity.z);
        let rate = if wanted == Vector3::ZERO {
            parts.pace.braking
        } else {
            parts.pace.acceleration
        };
        let flat = flat.move_toward(wanted, (rate * delta) as f32);
        let fall = if body.is_on_floor() {
            0.0
        } else {
            velocity.y + body.get_gravity().y * delta as f32
        };
        // `ActorBody` of the scene root walks up `MaxStepHeight` as it slides.
        body.call("slide_step", &[Vector3::new(flat.x, fall, flat.z).to_variant()]);
        let facing = self.running.as_ref().map(|r| r.facing(&body)).or_else(|| {
            (heading != Vector3::ZERO).then_some(heading)
        });
        if let Some(facing) = facing {
            turn(&body, facing, parts.pace.turn_degrees * delta);
        }
    }
}

/// Turns the model toward `toward`, at most `degrees` this step.
pub(super) fn turn(body: &Gd<CharacterBody3D>, toward: Vector3, degrees: f64) {
    let Some(mut visual) = body.try_get_node_as::<Node3D>("Visual") else {
        return;
    };
    if toward.x.abs() + toward.z.abs() < 0.001 {
        return;
    }
    // -Z is forward.
    let wanted = (-toward.x).atan2(-toward.z);
    let now = visual.get_rotation().y;
    let full = std::f32::consts::TAU;
    let difference = (wanted - now + full * 1.5).rem_euclid(full) - full * 0.5;
    let most = degrees.to_radians() as f32;
    visual.set_rotation(Vector3::new(0.0, now + difference.clamp(-most, most), 0.0));
}
