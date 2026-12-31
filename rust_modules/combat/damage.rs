//! One impact: what the attack brings to `HealthDamage`, and what follows from
//! the health it took. The formula, the rolls and the death are the
//! `AuraDamage` function of the game rules.

use godot::classes::CharacterBody3D;
use godot::global::{godot_error, godot_print, randf_range};
use godot::prelude::*;

use super::actor::CombatActor;
use super::asc::Asc;
use super::data::Motion;
use super::world::{self, Other};
use crate::data::DamageType;
use crate::modules::hit_receipt::{HitLedger, Receipt};

/// The attacker and its action, from the moment the attack was released.
#[derive(Clone)]
pub struct Blow {
    pub source: Other,
    pub motion: Motion,
    /// Where an explosion throws its targets from, instead of the attacker.
    pub origin: Option<Vector3>,
    session: Gd<Node>,
    /// `HealthDamage` as the attacker was at the release; `None` for an action
    /// that deals none.
    spec: Option<Gd<RefCounted>>,
    /// What the action deals before the target's defences.
    power: f64,
    /// Percent chance of the debuff of the spell, before resistance.
    debuff_chance: f64,
    ledger: HitLedger,
    /// Struck by hand, which is what draws blood.
    melee: bool,
}

impl Blow {
    /// An action with a damage curve deals what the curve says at the level of
    /// the attacker; any other its `Power` plus `level_power`, which is
    /// `PowerBonusPerLevel` of the attacker's archetype.
    pub fn new(source: Other, motion: Motion, session: Gd<Node>, level_power: f64) -> Self {
        let spec = release(&source);
        let curve: String = motion.row.damage_curve.to_string();
        let power = if curve.is_empty() {
            motion.power() + level_power
        } else {
            coefficient(&curve, source.asc.attribute("Level")).unwrap_or(0.0)
        };
        // A beam brings its debuff only with the tick of its release.
        let beam = motion
            .spell
            .as_ref()
            .is_some_and(|spell| spell.tick_seconds > 0.0);
        let debuff_chance = if beam { 0.0 } else { motion.row.debuff_chance };
        Self {
            source,
            motion,
            origin: None,
            session,
            spec,
            power,
            debuff_chance,
            ledger: HitLedger::default(),
            melee: false,
        }
    }

    pub fn by_hand(mut self) -> Self {
        self.melee = true;
        self
    }

    /// The last tick of a beam, which is the one that can stun.
    pub fn closing(mut self) -> Self {
        self.debuff_chance = self.motion.row.debuff_chance;
        self
    }

    /// One strike on one target, applied at most once. `strike` tells apart the
    /// impacts of one action, `distance` is from the centre of a radial one and
    /// `factor` the decay of a chain.
    pub fn land(&mut self, target: &Other, strike: u16, distance: Option<f64>, factor: f64) {
        if !target.alive() || target.player_side() == self.source.player_side() {
            return;
        }
        if !self.ledger.claim(strike, world::actor_ref(&target.body)) {
            return;
        }
        let Some(spec) = self.spec.clone() else {
            return;
        };
        if !self.at_impact(spec.clone(), target, distance, factor) {
            return;
        }
        self.shock(target);
        let asc = &target.asc;
        let before = asc.attribute("Health");
        // Its number is told below, with the block and the critical hit.
        if !asc.apply_spec(&spec) {
            // The tags of the effect forbid it on the dead and the invulnerable.
            godot_print!("combat: no damage applied");
            return;
        }
        let critical = taken(asc, "Status.CriticalHit", "CriticalHit");
        let blocked = taken(asc, "Status.Blocked", "BlockedHit");
        let debuffed = taken(asc, "Status.DebuffHit", "DebuffHit");
        let after = asc.attribute("Health");
        let receipt = Receipt::from_health(before, after);
        let loss = receipt.actual_loss;
        godot_print!(
            "combat: hit {loss:.1} ({before:.1} -> {after:.1}) {} on {}",
            self.source.body.get_name(),
            target.body.get_name()
        );
        if !receipt.had_effect() {
            return;
        }
        asc.cue(if target.player_side() {
            "Cue.Hurt.Player"
        } else {
            "Cue.Hurt.Enemy"
        });
        if self.melee && target.player_side() {
            asc.cue("Cue.Melee.Player");
        }
        self.source.asc.apply("CombatWindow");
        self.source.asc.apply_to(asc, "CombatWindow", None);
        self.tell(
            "hit_landed",
            &[
                target.position().to_variant(),
                loss.to_variant(),
                critical.to_variant(),
                blocked.to_variant(),
            ],
        );
        self.push(target, receipt.killed);
        if !receipt.killed {
            // As Unreal, only enemies react; refused by its tags while stunned
            // or shocked.
            if !target.player_side() {
                self.react(target);
            }
            if debuffed {
                self.debuff(target);
            }
        }
    }

    /// The damage, the radial numbers and the level coefficients, known only at
    /// the impact. False when a coefficient has no row.
    fn at_impact(
        &self,
        mut spec: Gd<RefCounted>,
        target: &Other,
        distance: Option<f64>,
        factor: f64,
    ) -> bool {
        let Some(kind) = damage_tag(self.motion.row.damage_type) else {
            return false;
        };
        let attacker = self.source.asc.attribute("Level");
        let defender = target.asc.attribute("Level");
        let (Some(penetration), Some(armor), Some(critical)) = (
            coefficient("ArmorPenetrationCoef", attacker),
            coefficient("EffectiveArmorCoef", defender),
            coefficient("CritResistanceCoef", defender),
        ) else {
            return false;
        };
        let mut bring = |tag: &str, value: f64| {
            let args = [StringName::from(tag).to_variant(), value.to_variant()];
            let taken = spec.try_call("set_by_caller", &args);
            if !taken.is_ok_and(|taken| taken.try_to().is_ok_and(|yes: bool| yes)) {
                godot_error!("combat: the spec did not take {tag}");
            }
        };
        bring(kind, self.power * factor);
        bring("Caller.ArmorPenCoef", penetration);
        bring("Caller.ArmorCoef", armor);
        bring("Caller.CritResistCoef", critical);
        bring("Caller.DebuffChance", self.debuff_chance);
        // The spec is shared by every target, so a radius of 0 is said too.
        let radius = distance.map_or(0.0, |_| self.motion.radius());
        bring("Caller.Distance", distance.map_or(0.0, |distance| distance));
        bring("Caller.Radius", radius);
        bring("Caller.InnerRatio", self.motion.row.inner_radius_ratio);
        true
    }

    /// The reaction lasts what the `Enemy` row of the target says.
    fn react(&self, target: &Other) {
        let Some(actor) = target.body.try_get_node_as::<CombatActor>("Combat") else {
            return;
        };
        let name = actor.bind().archetype_name().to_string();
        let Some(enemy) = super::data::enemy_of(&name) else {
            godot_error!("combat: Enemy has no row for {name}");
            return;
        };
        let caller = Some(("Caller.Duration", enemy.hit_react_seconds));
        self.source.asc.apply_to(&target.asc, "HitReact", caller);
    }

    /// A target of a beam does not react to hits until its next tick is due.
    fn shock(&self, target: &Other) {
        let Some(spell) = self.motion.spell.as_ref() else {
            return;
        };
        if spell.tick_seconds > 0.0 {
            let caller = Some(("Caller.Duration", spell.tick_seconds));
            self.source.asc.apply_to(&target.asc, "BeingShocked", caller);
        }
    }

    /// A target that dies takes the death impulse of the attack; one that
    /// lives is launched when the knockback roll says so.
    fn push(&self, target: &Other, killed: bool) {
        let row = &self.motion.row;
        let Some(mut actor) = target.body.try_get_node_as::<CombatActor>("Combat") else {
            return;
        };
        let Some(pitch) = super::data::constant("KnockbackPitchDegrees") else {
            return;
        };
        let pitch = pitch.to_radians() as f32;
        let from = self.origin.unwrap_or_else(|| self.source.position());
        let mut flat = target.position() - from;
        flat.y = 0.0;
        let flat = if flat == Vector3::ZERO {
            Vector3::FORWARD
        } else {
            flat.normalized()
        };
        let toward = flat * pitch.cos() + Vector3::UP * pitch.sin();
        if killed {
            // Unreal writes the impulse in centimetres a second.
            actor.bind_mut().struck = toward * (row.death_impulse / 100.0) as f32;
        } else if randf_range(0.0, 100.0) < row.knockback_chance {
            actor
                .bind_mut()
                .launch(toward * row.knockback_speed as f32);
        }
    }

    /// The debuff of the damage type: a tick at once, then one each period
    /// (`Effect.ExecuteOnApplication`).
    fn debuff(&self, target: &Other) {
        let row = &self.motion.row;
        let Some(effect) = debuff_of(row.damage_type) else {
            return;
        };
        let mut values = Dictionary::<StringName, f64>::new();
        values.set(&StringName::from("Caller.Duration"), row.debuff_duration);
        values.set(&StringName::from("Caller.Loss"), row.debuff_damage);
        values.set(&StringName::from("Caller.PeriodicFraction"), 1.0);
        let source = &self.source.asc;
        if source.apply_to_with_values(&target.asc, effect, &values) {
            godot_print!("combat: debuff {effect}");
        }
    }

    fn tell(&self, method: &str, args: &[Variant]) {
        let mut session = self.session.clone();
        if let Err(error) = session.try_call(method, args) {
            godot_error!("combat: the session did not take {method}: {error}");
        }
    }
}

/// Tells the session the health a debuff tick takes: Unreal shows its number.
/// A tick is what an effect of `PeriodicExecution` takes; a direct hit is told
/// by `Blow::land`.
pub fn watch_ticks(asc: &Asc, body: &Gd<CharacterBody3D>, session: &Gd<Node>) {
    let body = body.clone();
    let mut session = session.clone();
    let heard = Callable::from_fn("debuff_tick", move |said| {
        let value = |index: usize| said.get(index).and_then(|v| v.try_to::<f64>().ok());
        let (Some(old), Some(new)) = (value(1), value(2)) else {
            return;
        };
        if new >= old || said.first().is_none_or(|name| name.to_string() != "Health") {
            return;
        }
        let effect = said
            .get(3)
            .and_then(|notice| notice.try_to::<Gd<Object>>().ok())
            .and_then(|mut notice| notice.try_call("effect_name", &[]).ok());
        let Some(effect) = effect else {
            godot_error!("combat: a health notice did not say its effect");
            return;
        };
        if !crate::data::effects::row(&effect.to_string())
            .is_some_and(|row| row.execution == "PeriodicExecution")
        {
            return;
        }
        let at = body.get_global_position().to_variant();
        session.call_deferred("report_tick", &[at, (old - new).to_variant()]);
    });
    asc.0.clone().connect("attribute_changed", &heard);
}

/// Whether the execution reported `tag`; the effect that carried it goes.
fn taken(asc: &Asc, tag: &str, effect: &str) -> bool {
    let found = asc.has_tag(tag);
    if found {
        asc.remove(effect);
    }
    found
}

/// The value of a level in a row of the `Curve` table.
fn coefficient(name: &str, level: f64) -> Option<f64> {
    let found = crate::data::curve::row(name).and_then(|curve| {
        curve
            .values
            .get(level.max(0.0) as usize)
            .or_else(|| curve.values.last())
            .copied()
    });
    if found.is_none() {
        godot_error!("combat: Curve has no row {name}");
    }
    found
}

/// The effect the debuff of a damage type is.
fn debuff_of(kind: DamageType) -> Option<&'static str> {
    match kind {
        DamageType::Fire => Some("Burn"),
        DamageType::Shock => Some("ShockStun"),
        DamageType::Arcane => Some("DebuffArcane"),
        DamageType::Physical => Some("DebuffPhysical"),
        _ => None,
    }
}

/// Every debuff a damage type leaves.
pub fn debuffs() -> impl Iterator<Item = &'static str> {
    [
        DamageType::Physical,
        DamageType::Fire,
        DamageType::Shock,
        DamageType::Arcane,
    ]
    .into_iter()
    .filter_map(debuff_of)
}

fn damage_tag(kind: DamageType) -> Option<&'static str> {
    match kind {
        DamageType::Physical => Some("Damage.Physical"),
        DamageType::Fire => Some("Damage.Fire"),
        DamageType::Shock => Some("Damage.Shock"),
        DamageType::Arcane => Some("Damage.Arcane"),
        _ => None,
    }
}

/// The spec of `HealthDamage`. GAS captures the source attributes here.
fn release(source: &Other) -> Option<Gd<RefCounted>> {
    let values = Dictionary::<StringName, f64>::new();
    source.asc.make_spec("HealthDamage", &values)
}
