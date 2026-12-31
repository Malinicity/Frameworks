//! Staging the enemies of a trigger and the minions a shaman calls.

use godot::classes::{CharacterBody3D, Node3D, PackedScene};
use godot::global::{godot_error, godot_print};
use godot::prelude::*;
use godot::tools::try_load;
use states_godot::QueryRunner;

use super::director::{Context, EncounterDirector, Enemy};
use super::drops::draw;
use super::{plan, rules};
use crate::data;
use crate::modules::combat::actor::{CombatActor, bases_at};
use crate::modules::combat::asc::Asc;
use crate::modules::domain_ids::{EncounterId, SpawnId};

/// The query of `ai.fwdoc` that ranks the free floor around a spawn marker.
const SPAWN_QUERY: &str = "SpawnSpot";
/// The `Spell` row of the shaman's call.
const SUMMON: &str = "Summon";

/// An encounter whose queries still look for where its enemies will stand.
pub struct Staging {
    pub id: EncounterId,
    /// In the order of the roster.
    spots: Vec<Spot>,
}

struct Spot {
    marker: u32,
    /// The height the marker was authored at.
    height: f32,
    asked: Gd<QueryRunner>,
    found: Option<Vec<Vector3>>,
}

/// A minion that waits for its turn to stand up.
pub struct Call {
    pub owner: InstanceId,
    encounter: EncounterId,
    archetype: String,
    at: Vector3,
}

impl Staging {
    /// Keeps the answer of every query that has one.
    pub(super) fn collect(&mut self) {
        for spot in &mut self.spots {
            if spot.found.is_some() || !spot.asked.is_instance_valid() {
                continue;
            }
            let runner = spot.asked.bind();
            if !runner.is_running() {
                let points = runner.points();
                let height = spot.height;
                let at = |point: &Vector3| Vector3::new(point.x, height, point.z);
                spot.found = Some(points.as_slice().iter().map(at).collect());
            }
        }
    }

    pub(super) fn ready(&self) -> bool {
        self.spots.iter().all(|spot| spot.found.is_some())
    }
}

impl EncounterDirector {
    /// Asks, from each spawn marker of `id`, where its enemy can stand.
    pub(super) fn ask_spawns(
        &mut self,
        context: &Context,
        id: EncounterId,
    ) -> Result<Staging, String> {
        let row = data::encounter::row(id.name()).ok_or("no Encounter row")?;
        let spawns = context
            .sector
            .get_node_or_null(format!("Encounters/{}/Spawns", id.name()).as_str())
            .ok_or("no node Spawns")?;
        let mut markers: Vec<(u32, Gd<Node3D>)> = spawns
            .get_children()
            .iter_shared()
            .filter_map(|node| {
                let number = node.get_name().to_string().parse().ok()?;
                Some((number, node.try_cast::<Node3D>().ok()?))
            })
            .collect();
        markers.sort_by_key(|(number, _)| *number);
        if markers.len() < row.roster.len() {
            return Err(format!(
                "{} markers for {} enemies",
                markers.len(),
                row.roster.len()
            ));
        }
        let heard = self.to_gd().callable("spot_found");
        let mut spots = Vec::new();
        for (number, marker) in markers.into_iter().take(row.roster.len()) {
            let height = marker.get_global_position().y;
            let querier = marker.upcast::<Node>();
            let mut asked = QueryRunner::ask(&querier, SPAWN_QUERY, 0)
                .ok_or_else(|| format!("spawn {number} could not be looked for"))?;
            asked.connect("finished", &heard);
            spots.push(Spot {
                marker: number,
                height,
                asked,
                found: None,
            });
        }
        Ok(Staging { id, spots })
    }

    /// All the enemies of a trigger, in the sector and ready, or none of them.
    pub(super) fn stage(&mut self, context: &Context, staging: Staging) -> Result<(), String> {
        let id = staging.id;
        let row = data::encounter::row(id.name()).ok_or("no Encounter row")?;
        let level = row.enemy_level as f64;
        let clearance = context.rule.spawn_clearance as f32;
        let mut taken: Vec<Vector3> = Vec::new();
        let mut enemies: Vec<Enemy> = Vec::new();
        for (ordinal, (archetype, spot)) in (1_u16..).zip(row.roster.iter().zip(staging.spots)) {
            let staged = spot
                .found
                .into_iter()
                .flatten()
                .find(|point| {
                    taken
                        .iter()
                        .all(|held| held.distance_to(*point) >= clearance)
                })
                .ok_or_else(|| format!("no floor at spawn {}", spot.marker))
                .and_then(|point| {
                    taken.push(point);
                    instantiate(context, archetype, point)
                });
            match staged {
                Ok(mut body) => {
                    // The log tells actors apart by name.
                    body.set_name(&format!("{archetype}{ordinal}"));
                    enemies.push(Enemy {
                        body,
                        archetype: archetype.clone(),
                        spawn: SpawnId {
                            encounter: id,
                            ordinal,
                        },
                    });
                }
                Err(why) => {
                    for enemy in enemies {
                        enemy.body.free();
                    }
                    return Err(why);
                }
            }
        }
        for enemy in &enemies {
            self.enter(context, enemy.body.clone(), level);
        }
        godot_print!(
            "encounters: {} active, {} enemies of level {level}",
            id.name(),
            enemies.len()
        );
        self.enemies.append(&mut enemies);
        Ok(())
    }

    /// Adds a staged enemy to the sector and gives it its level.
    fn enter(&mut self, context: &Context, body: Gd<CharacterBody3D>, level: f64) {
        let mut sector = context.sector.clone();
        {
            let _open = self.base_mut();
            sector.add_child(&body);
        }
        let Some(asc) = body.get_node_or_null("ASC").map(Asc) else {
            godot_error!("encounters: an enemy has no ASC");
            return;
        };
        let set = asc.apply_to(&asc, "SetLevel", Some(("Caller.Value.Level", level)));
        // The primary attributes of its class at that level.
        let classed = body
            .try_get_node_as::<CombatActor>("Combat")
            .map(|actor| actor.bind().archetype_name().to_string())
            .and_then(|name| {
                let row = rules::archetype(&name)?;
                Some(asc.apply_with_values("InitActor", &bases_at(&name, &row, level)))
            });
        if !set || classed != Some(true) || !asc.apply("RefillVitals") {
            godot_error!("encounters: the level {level} was not set");
        }
    }

    /// The call of a shaman, as Unreal: `Count` minions of its classes, spread
    /// ahead of it at a random distance, one every `StepSeconds`.
    pub fn summon(&mut self, owner: &Gd<CharacterBody3D>, archetype: &str) {
        let (Some(context), Some(classes), Some(spell)) = (
            self.context(),
            rules::enemy_of(archetype).map(|row| row.minions),
            data::spell::row(SUMMON),
        ) else {
            return;
        };
        let id = owner.instance_id();
        let Some(encounter) = self
            .enemies
            .iter()
            .find(|enemy| enemy.body.instance_id() == id)
            .map(|enemy| enemy.spawn.encounter)
        else {
            return;
        };
        let ahead = -owner.get_global_transform().basis.col_c();
        let ahead = Vector3::new(ahead.x, 0.0, ahead.z).try_normalized();
        let ahead = ahead.unwrap_or(Vector3::FORWARD);
        let at = owner.get_global_position();
        let count = spell.count.max(0) as usize;
        let mut calls: Vec<Call> = Vec::new();
        for turn in plan::spread(count, spell.spread_degrees) {
            let (Some(far), Some(class)) = (draw(), draw()) else {
                godot_error!("encounters: the call was not rolled");
                return;
            };
            let reach = spell.min_distance + (spell.max_distance - spell.min_distance) * far;
            let aside = ahead.rotated(Vector3::UP, turn.to_radians() as f32) * reach as f32;
            let Some(archetype) = classes.get(plan::pick(class, classes.len())) else {
                godot_error!("encounters: {archetype} calls no class");
                return;
            };
            calls.push(Call {
                owner: id,
                encounter,
                archetype: archetype.clone(),
                at: context.floor(at + aside),
            });
        }
        // Unreal shuffles where they stand up.
        for last in (1..calls.len()).rev() {
            let Some(other) = draw() else {
                break;
            };
            calls.swap(last, plan::pick(other, last + 1));
        }
        godot_print!("encounters: {} minions called", calls.len());
        self.calls.append(&mut calls);
        self.wait = 0.0;
    }

    /// The next waiting minion, once its turn comes.
    pub(super) fn step_calls(&mut self, context: &Context, delta: f64) {
        self.minions.retain(|(_, body)| body.is_instance_valid());
        self.wait -= delta;
        if self.wait > 0.0 || self.calls.is_empty() {
            return;
        }
        let call = self.calls.remove(0);
        // A fallen caller calls no more.
        if !self
            .enemies
            .iter()
            .any(|enemy| enemy.body.instance_id() == call.owner)
        {
            return;
        }
        let (Some(spell), Some(level)) = (
            data::spell::row(SUMMON),
            rules::constant("MinionLevel"),
        ) else {
            return;
        };
        self.wait = spell.step_seconds;
        let mut body = match instantiate(context, &call.archetype, call.at) {
            Ok(body) => body,
            Err(why) => {
                godot_error!("encounters: no minion: {why}");
                return;
            }
        };
        self.summoned = self.summoned.saturating_add(1);
        let ordinal = context.rule.called_ordinal_base;
        let ordinal = ordinal.saturating_add(i64::from(self.summoned));
        let ordinal = ordinal.clamp(0, i64::from(u16::MAX)) as u16;
        body.set_name(&format!("{}{ordinal}", call.archetype));
        rise(context, call.at);
        self.enter(context, body.clone(), level);
        self.minions.push((call.owner, body.clone()));
        self.enemies.push(Enemy {
            body,
            archetype: call.archetype,
            spawn: SpawnId {
                encounter: call.encounter,
                ordinal,
            },
        });
    }
}

/// Unreal's effect on the ground where a minion stands up; it frees itself.
fn rise(context: &Context, at: Vector3) {
    let path = GString::from("res://scenes/shared/vfx_ground_summon.tscn");
    let ground = try_load::<PackedScene>(&path)
        .ok()
        .and_then(|scene| scene.try_instantiate_as::<Node3D>());
    let Some(mut ground) = ground else {
        godot_error!("encounters: no ground effect of a summon");
        return;
    };
    let mut sector = context.sector.clone();
    sector.add_child(&ground);
    ground.set_global_position(at);
}

/// The scene the Archetype row names, told its row, placed at `point`.
fn instantiate(
    context: &Context,
    archetype: &str,
    point: Vector3,
) -> Result<Gd<CharacterBody3D>, String> {
    let row = rules::archetype(archetype).ok_or_else(|| format!("no row {archetype}"))?;
    let scene = try_load::<PackedScene>(&GString::from(row.scene.as_str()))
        .map_err(|error| format!("no scene for {archetype}: {error}"))?;
    let mut body = scene
        .try_instantiate_as::<CharacterBody3D>()
        .ok_or_else(|| format!("the scene of {archetype} is no body"))?;
    let Some(mut combat) = body.get_node_or_null("Combat") else {
        body.free();
        return Err(format!("the scene of {archetype} has no node Combat"));
    };
    combat.set("archetype", &GString::from(archetype).to_variant());
    body.set_position(context.sector.to_local(point));
    Ok(body)
}
