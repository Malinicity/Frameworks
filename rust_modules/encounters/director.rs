//! `EncounterDirector`, one per combat sector, as Unreal's spawn volumes: the
//! first time the player enters a trigger all its enemies stand up at once, for
//! good. Nothing is locked and no order is asked.

use godot::classes::{Area3D, CharacterBody3D, INode, NavigationServer3D, Node3D};
use godot::global::{godot_error, godot_print};
use godot::prelude::*;

use super::drops::Loose;
use super::rules;
use super::spawn::{Call, Staging};
use crate::data::EncounterRuleRow;
use crate::modules::combat::asc::Asc;
use crate::modules::combat::session::CombatSession;
use crate::modules::combat::world::Other;
use crate::modules::domain_ids::{EncounterId, SpawnId};

pub const GROUP: &str = "encounter_director";
/// The group of the one living player, asked for by the queries of `ai.fwdoc`.
pub const PLAYER_GROUP: &str = "ai_player";

/// A standing enemy. Its death is `State.Dead`; it then leaves this list.
pub struct Enemy {
    pub body: Gd<CharacterBody3D>,
    pub archetype: String,
    pub spawn: SpawnId,
}

/// What one physics step works with.
pub struct Context {
    pub session: Gd<CombatSession>,
    pub sector: Gd<Node3D>,
    pub player: Option<Other>,
    pub rule: EncounterRuleRow,
}

impl Context {
    /// A hook of the session, see `combat/hooks.rs`.
    pub fn tell(&self, method: &str, args: &[Variant]) -> Variant {
        let mut node = self.session.clone().upcast::<godot::classes::Node>();
        match node.try_call(method, args) {
            Ok(answer) => answer,
            Err(error) => {
                godot_error!("encounters: the session refused {method}: {error}");
                Variant::nil()
            }
        }
    }

    /// Whether the player has already set off the trigger of `id`: the run
    /// keeps it, so it stays so after a load.
    pub fn reached(&self, id: EncounterId) -> bool {
        self.tell("is_cleared", &[GString::from(id.name()).to_variant()])
            .try_to::<bool>()
            .is_ok_and(|reached| reached)
    }

    pub fn living_player(&self) -> Option<&Other> {
        self.player.as_ref().filter(|player| player.alive())
    }

    /// The floor of the navigation mesh nearest to `at`.
    pub fn floor(&self, at: Vector3) -> Vector3 {
        self.sector.get_world_3d().map_or(at, |space| {
            NavigationServer3D::singleton().map_get_closest_point(space.get_navigation_map(), at)
        })
    }

    /// The encounters of this sector.
    pub fn encounters(&self) -> Vec<(EncounterId, Gd<Node>)> {
        let Some(holder) = self.sector.get_node_or_null("Encounters") else {
            return Vec::new();
        };
        holder
            .get_children()
            .iter_shared()
            .filter_map(|node| {
                let id = EncounterId::from_name(&node.get_name().to_string())?;
                Some((id, node))
            })
            .collect()
    }
}

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct EncounterDirector {
    /// The living enemies of the sector, minions among them.
    pub(super) enemies: Vec<Enemy>,
    /// Every minion still in the scene, by who called it.
    pub(super) minions: Vec<(InstanceId, Gd<CharacterBody3D>)>,
    pub(super) calls: Vec<Call>,
    /// Seconds until the next waiting minion.
    pub(super) wait: f64,
    /// Minions called so far, for their ordinals.
    pub(super) summoned: u16,
    pub(super) loose: Vec<Loose>,
    /// Triggers whose spawn points are still looked for.
    staging: Vec<Staging>,
    /// An encounter that could not be staged is not tried again every frame.
    failed: Vec<EncounterId>,
    pub(super) base: Base<Node>,
}

#[godot_api]
impl INode for EncounterDirector {
    fn enter_tree(&mut self) {
        self.base_mut().add_to_group(GROUP);
    }

    fn physics_process(&mut self, delta: f64) {
        let Some(context) = self.context() else {
            return;
        };
        self.step_enemies(&context);
        self.try_activate(&context);
        self.step_staging(&context);
        self.step_calls(&context, delta);
        self.step_pickups(&context, delta);
    }
}

#[godot_api]
impl EncounterDirector {
    /// A spawn query answered; its runner leaves after this.
    #[func]
    fn spot_found(&mut self, _found: bool) {
        for staging in &mut self.staging {
            staging.collect();
        }
    }
}

impl EncounterDirector {
    pub(super) fn context(&self) -> Option<Context> {
        let node = self.to_gd().upcast::<Node>();
        let session = node
            .get_tree()
            .get_first_node_in_group("session")?
            .try_cast::<CombatSession>()
            .ok()?;
        let sector = node.get_parent()?.try_cast::<Node3D>().ok()?;
        let player = session.bind().player().and_then(Other::of);
        if let Some(player) = &player {
            // A dead player is seen by no query.
            let mut body = player.body.clone();
            match (player.alive(), body.is_in_group(PLAYER_GROUP)) {
                (true, false) => body.add_to_group(PLAYER_GROUP),
                (false, true) => body.remove_from_group(PLAYER_GROUP),
                _ => {}
            }
        }
        Some(Context {
            session,
            sector,
            player,
            rule: rules::encounter_rule()?,
        })
    }

    /// One when `owner` may call now: it and what it still waits for are fewer
    /// than `SummonBelowMinions`. Its dead count until their bodies leave.
    pub fn call_room(&self, owner: &Gd<CharacterBody3D>) -> i64 {
        let Some(below) = rules::constant("SummonBelowMinions") else {
            return 0;
        };
        let id = owner.instance_id();
        let standing = self
            .minions
            .iter()
            .filter(|(caller, body)| *caller == id && body.is_instance_valid())
            .count();
        let waiting = self.calls.iter().filter(|call| call.owner == id).count();
        i64::from(((standing + waiting) as f64) < below)
    }

    fn try_activate(&mut self, context: &Context) {
        let Some(player) = context.living_player() else {
            return;
        };
        for (id, node) in context.encounters() {
            if self.staging.iter().any(|staging| staging.id == id) || context.reached(id) {
                continue;
            }
            let Some(trigger) = node.try_get_node_as::<Area3D>("Trigger") else {
                godot_error!("encounters: {} has no trigger", id.name());
                continue;
            };
            let inside = trigger
                .get_overlapping_bodies()
                .iter_shared()
                .any(|body| body.instance_id() == player.body.instance_id());
            if !inside {
                self.failed.retain(|failed| *failed != id);
            } else if !self.failed.contains(&id) {
                match self.ask_spawns(context, id) {
                    Ok(staging) => self.staging.push(staging),
                    Err(why) => self.stay_dormant(id, &why),
                }
            }
        }
    }

    /// The enemies enter once every spawn of their trigger has its answer.
    fn step_staging(&mut self, context: &Context) {
        while let Some(at) = self.staging.iter().position(Staging::ready) {
            let staging = self.staging.remove(at);
            let id = staging.id;
            match self.stage(context, staging) {
                Ok(()) => {
                    let name = GString::from(id.name()).to_variant();
                    context.tell("encounter_cleared", &[name]);
                }
                Err(why) => self.stay_dormant(id, &why),
            }
        }
    }

    fn stay_dormant(&mut self, id: EncounterId, why: &str) {
        self.failed.push(id);
        godot_error!("encounters: {} stays dormant: {why}", id.name());
    }

    /// The fallen leave their loot; `combat/death.rs` does the rest.
    fn step_enemies(&mut self, context: &Context) {
        let mut fallen: Vec<Gd<CharacterBody3D>> = Vec::new();
        self.enemies.retain(|enemy| {
            if !enemy.body.is_instance_valid() {
                godot_error!("encounters: {} left the scene alive", enemy.archetype);
                return false;
            }
            let asc = enemy.body.get_node_or_null("ASC");
            let dead = asc.is_some_and(|asc| Asc(asc).has_tag("State.Dead"));
            if dead {
                godot_print!("encounters: {} {} fell", enemy.archetype, enemy.spawn.ordinal);
                fallen.push(enemy.body.clone());
            }
            !dead
        });
        for body in fallen {
            let Some(asc) = body.get_node_or_null("ASC").map(Asc) else {
                continue;
            };
            let ahead = -body.get_global_transform().basis.col_c();
            let level = asc.attribute("Level");
            self.drop_loot(context, level, body.get_global_position(), ahead);
        }
    }
}
