//! The ability an actor runs. GAS owns its timeline: the graph waits, commits and
//! ends, and says by events what the world must show. The actor keeps only what
//! GAS cannot: what was aimed at. Signals are heard deferred.

use godot::classes::CharacterBody3D;
use godot::global::{godot_error, godot_print};
use godot::prelude::*;

use super::actor::{CombatActor, Intent, Parts, turn};
use super::damage::Blow;
use super::data::Motion;
use super::strikes::{self, Aim, spells};
use super::world::{self, Other, engine, plain};
use crate::data::Targeting;
use crate::modules::targeting::{
    self, CandidateFacts, Facts, GroundFacts, ResolvedTarget, TargetRequest, TargetRule,
    TargetShape,
};

mod spell_cast;

use spell_cast::motion_of;

/// `Object.CONNECT_DEFERRED`: a signal is heard after the tree has finished its tick.
const DEFERRED: i64 = 1;

/// Why GAS will not activate: it is cooling down, or it is not paid or granted.
pub const ON_COOLDOWN: &str = "on cooldown";
pub const UNPAID: &str = "not enough mana or not granted";

/// The aim of the ability that runs.
pub struct Running {
    name: String,
    motion: Motion,
    target: Option<Gd<CharacterBody3D>>,
    point: Vector3,
    /// The shards already raised by this run.
    shards: usize,
}

impl Running {
    /// A ring or a held spell keeps the actor where it casts.
    pub fn rooted(&self) -> bool {
        self.motion.row.expand_time > 0.0 || spells::roots(&self.name)
    }

    /// The living or fallen target that is still in the world.
    fn body(&self) -> Option<Gd<CharacterBody3D>> {
        self.target.clone().filter(|target| target.is_instance_valid())
    }

    fn goal(&self) -> Vector3 {
        self.body()
            .map_or(self.point, |target| target.get_global_position())
    }

    pub fn facing(&self, body: &Gd<CharacterBody3D>) -> Vector3 {
        // A ring goes all round: as Unreal, its caster does not turn for it.
        if self.motion.row.expand_time > 0.0 {
            return Vector3::ZERO;
        }
        self.goal() - body.get_global_position()
    }
}

pub fn listen(asc: &mut Gd<Node>, actor: &Gd<CombatActor>) {
    for (signal, method) in [
        ("ability_activated", "on_activated"),
        ("ability_runtime_ended", "on_ended"),
        ("gameplay_event_received", "on_event"),
        ("tag_added", "on_tag"),
    ] {
        let heard = Callable::from_object_method(actor, method);
        let args = [
            StringName::from(signal).to_variant(),
            heard.to_variant(),
            DEFERRED.to_variant(),
        ];
        if asc.try_call("connect", &args).is_err() {
            godot_error!("combat: {signal} was not connected");
        }
    }
    // Once the actor is set up: it is still borrowed here.
    actor
        .clone()
        .upcast::<Node>()
        .call_deferred("arm_spells", &[]);
}

/// What a notice of GAS tells by `method`.
fn told<T: FromGodot>(notice: &mut Gd<RefCounted>, method: &str) -> Option<T> {
    let found = notice
        .try_call(method, &[])
        .ok()
        .and_then(|value| value.try_to::<T>().ok());
    if found.is_none() {
        godot_error!("combat: a notice has no {method}");
    }
    found
}

fn shape(targeting: &Targeting, named: bool, force: bool) -> TargetShape {
    match targeting {
        Targeting::Actor if force && !named => TargetShape::Direction,
        Targeting::Actor => TargetShape::Actor,
        Targeting::Direction => TargetShape::ActorOrDirection,
        Targeting::Self_ => TargetShape::SelfCast,
        Targeting::Ground | Targeting::Point => TargetShape::Ground,
    }
}

/// What the player asked to cast at, checked against the world.
fn resolve(
    parts: &Parts,
    motion: &Motion,
    target: Option<Gd<CharacterBody3D>>,
    point: Vector3,
    force: bool,
) -> Result<(Option<Gd<CharacterBody3D>>, Vector3), String> {
    let mut space = parts.body.get_world_3d().ok_or("no world")?;
    let origin = parts.body.get_global_position();
    let lift = parts.me().lift();
    let named = target.and_then(Other::of);
    let range = motion.row.range as f32;
    let rule = TargetRule {
        shape: shape(&motion.row.targeting, named.is_some(), force),
        max_range: if range > 0.0 { range } else { f32::MAX },
        clamp_to_range: false,
    };
    let request = TargetRequest {
        point: Some(plain(point)),
        target: named.as_ref().map(|t| world::actor_ref(&t.body)),
    };
    let facts = Facts {
        origin: plain(origin),
        candidate: named.as_ref().map(|t| CandidateFacts {
            actor: world::actor_ref(&t.body),
            position: plain(t.position()),
            alive: t.alive(),
            hostile: t.player_side() != parts.me().player_side(),
            in_session: t.body.is_inside_tree(),
            line_of_sight: world::sees(&mut space, origin + lift, t.middle()),
        }),
        ground: Some(GroundFacts {
            navigable: world::navigable(&space, point),
            line_of_sight: world::sees(&mut space, origin + lift, point + lift),
        }),
    };
    let resolved = targeting::resolve(rule, &request, &facts)
        .map_err(|refusal| format!("{refusal:?}"))?;
    Ok(match resolved {
        ResolvedTarget::Actor(_) => (named.map(|t| t.body), point),
        ResolvedTarget::Ground(at) => (None, engine(at.get())),
        ResolvedTarget::SelfActor | ResolvedTarget::Direction(_) => (None, point),
    })
}

#[godot_api(secondary)]
impl CombatActor {
    #[func]
    fn on_activated(&mut self, mut notice: Gd<RefCounted>) {
        let name = told::<StringName>(&mut notice, "ability_name").map(|name| name.to_string());
        let player = self
            .parts
            .as_ref()
            .is_some_and(|parts| parts.asc.has_tag("Faction.Player"));
        // A tick of a channel is an ability of its own, not the run that is aimed.
        let other = self
            .running
            .as_ref()
            .is_some_and(|held| name.as_ref().is_some_and(|name| *name != held.name));
        if other {
            // The tree does not wait for an attack to end, so an enemy's next
            // attack takes the aim over. Anything else leaves it.
            let attack = !player
                && name
                    .as_ref()
                    .is_some_and(|name| Motion::new(name, 1).is_some());
            if !attack {
                return;
            }
            self.running = None;
            self.end_cast_nodes();
        }
        if let Some(number) = told(&mut notice, "activation_number") {
            self.activation = number;
        }
        // The tree's `do ability` starts an ability that nothing else announces.
        if let Some(name) = name
            && !player
        {
            self.answer_aim(&name);
        }
    }

    #[func]
    fn on_ended(&mut self, mut notice: Gd<RefCounted>) {
        if told::<i64>(&mut notice, "activation_number") != Some(self.activation) {
            return;
        }
        self.close_channel();
        let Some(running) = self.running.take() else {
            return;
        };
        if let Some(cancelled) = told::<i64>(&mut notice, "was_cancelled") {
            godot_print!(
                "combat: {} ended, cancelled {cancelled} ({})",
                running.name,
                self.who()
            );
        }
        self.end_cast_nodes();
    }

    #[func]
    fn on_event(&mut self, mut notice: Gd<RefCounted>) {
        let Some(tag) = told::<StringName>(&mut notice, "event_tag") else {
            return;
        };
        match tag.to_string().as_str() {
            "Event.Cast.Act" => self.act(),
            "Event.Cast.Pulse" => self.spell_pulse(),
            _ => {}
        }
    }

    #[func]
    fn on_tag(&mut self, name: StringName) {
        if name == "State.Dead" {
            self.die();
        }
    }
}

impl CombatActor {
    /// Activates `name` at the target or point the player chose.
    pub fn request_cast(
        &mut self,
        name: &str,
        target: Option<Gd<CharacterBody3D>>,
        point: Vector3,
        force: bool,
    ) -> Result<(), String> {
        let parts = self.parts.clone().ok_or("not set up")?;
        if !self.alive() {
            return Err("dead".into());
        }
        if parts.asc.has_tag("State.Stunned") || parts.asc.has_tag("State.HitReact") {
            return Err("interrupted".into());
        }
        if self.running.is_some() {
            return Err("busy".into());
        }
        // A channel is paid by the tick: the first one has to be affordable.
        let tick = spells::spell(name)
            .filter(|row| row.tick_seconds > 0.0)
            .map(|_| [name, "Drain"].concat());
        if !parts.asc.can_activate(name)
            || tick.is_some_and(|tick| !parts.asc.can_activate(&tick))
        {
            let cooling = parts.asc.cooldown_remaining(name) != 0.0;
            return Err(if cooling { ON_COOLDOWN } else { UNPAID }.into());
        }
        let motion = motion_of(name, parts.asc.ability_level(name)).ok_or("no row of the action")?;
        let (target, point) = resolve(&parts, &motion, target, point, force)?;
        self.running = Some(Running {
            name: name.to_string(),
            motion,
            target,
            point,
            shards: 0,
        });
        self.intent = Intent::Idle;
        if !parts.asc.try_activate(name) {
            self.running = None;
            return Err("the activation was refused".into());
        }
        godot_print!("combat: cast {name} ({})", self.who());
        parts.asc.cue(&format!("Cue.{name}"));
        // A spell leaves before a slow turn ends: the player faces it at once.
        if spells::spell(name).is_some()
            && let Some(running) = self.running.as_ref()
        {
            turn(&parts.body, running.facing(&parts.body), 360.0);
        }
        if let Some(under) = parts.body.get_parent() {
            spells::begin(&self.to_gd(), &parts.me(), &self.looks(), &under, name);
        }
        Ok(())
    }

    /// Where the running cast is now aimed.
    pub fn aim_at(&mut self, point: Vector3) {
        if let Some(running) = self.running.as_mut() {
            running.point = point;
            running.target = None;
        }
    }

    /// An ability that started with no request is the tree's attack: it is aimed
    /// at the player.
    fn answer_aim(&mut self, name: &str) {
        if self.running.as_ref().is_some_and(|held| held.name == name) {
            return;
        }
        let Some(parts) = self.parts.clone() else {
            return;
        };
        let from = parts.body.clone().upcast::<Node>();
        let player = world::actors(&from)
            .into_iter()
            .find(Other::player_side);
        let motion = Motion::new(name, parts.asc.ability_level(name));
        let (Some(player), Some(motion)) = (player, motion) else {
            godot_print!("combat: {name} has nothing to aim at");
            parts.asc.cancel(name);
            return;
        };
        let named = matches!(
            motion.row.targeting,
            Targeting::Actor | Targeting::Direction
        );
        self.running = Some(Running {
            name: name.to_string(),
            point: player.position(),
            target: named.then_some(player.body),
            motion,
            shards: 0,
        });
        godot_print!("combat: cast {name} ({})", self.who());
        parts.asc.cue(&format!("Cue.{name}"));
    }

    pub(super) fn blow(&self) -> Option<(Blow, Gd<Node>)> {
        let (parts, running) = (self.parts.as_ref()?, self.running.as_ref()?);
        // The curve of a spell already holds what its level adds.
        let bonus = match spells::spell(&running.name) {
            Some(_) => 0.0,
            None => parts.level_bonus,
        };
        let blow = Blow::new(
            parts.me(),
            running.motion.clone(),
            parts.session.clone(),
            bonus,
        );
        Some((blow, parts.body.get_parent()?))
    }

    fn act(&mut self) {
        // The aim of the cast has said what it had to.
        self.end_cast_nodes();
        let Some((blow, under)) = self.blow() else {
            return;
        };
        let Some(running) = self.running.as_ref() else {
            return;
        };
        let from = blow.source.position();
        let mut forward = running.goal() - from;
        forward.y = 0.0;
        let aim = Aim {
            from,
            forward: if forward == Vector3::ZERO {
                Vector3::FORWARD
            } else {
                forward.normalized()
            },
            target: running.body(),
            point: running.goal(),
        };
        godot_print!("combat: {} acts ({})", running.name, self.who());
        let spell = spells::spell(&running.name);
        strikes::release(blow, &self.looks(), &under, aim, spell);
    }

    pub fn idle(&self) -> bool {
        self.running.is_none()
    }

    /// The ability being cast, for the visual to play its montage; empty at rest.
    pub fn casting(&self) -> String {
        self.running
            .as_ref()
            .map_or_else(String::new, |running| running.name.clone())
    }

    /// Whether a cast of `name` would not be refused for the state of the actor.
    pub fn ready_to_cast(&self, name: &str) -> bool {
        self.idle()
            && self.parts.as_ref().is_some_and(|parts| {
                !parts.asc.has_tag("State.Stunned")
                    && !parts.asc.has_tag("State.HitReact")
                    && parts.asc.can_activate(name)
            })
    }

    fn free_group(&self, group: fn(&Gd<CharacterBody3D>) -> StringName) {
        let Some(parts) = self.parts.as_ref() else {
            return;
        };
        if parts.body.is_inside_tree() {
            parts
                .body
                .get_tree()
                .call_group(&group(&parts.body), "queue_free", &[]);
        }
    }

    fn end_cast_nodes(&self) {
        self.free_group(strikes::cast_group);
    }

    /// Removes what this actor released, as its death or despawn does.
    pub fn drop_released(&self) {
        self.free_group(strikes::released_group);
    }
}
