//! What other modules tell or ask the session: encounters, kills and hits.
//! Call them on the first node of the group `session`.

use godot::global::{godot_error, godot_print};
use godot::prelude::*;

use super::asc::Asc;
use super::ranks;
use super::session::CombatSession;
use crate::modules::domain_ids::EncounterId;

fn encounter(id: &GString) -> Option<EncounterId> {
    let found = EncounterId::from_name(&id.to_string());
    if found.is_none() {
        godot_error!("combat: {id} is not an encounter id");
    }
    found
}

#[godot_api(secondary)]
impl CombatSession {
    #[func]
    fn encounter_cleared(&mut self, id: GString) {
        if let (Some(run), Some(id)) = (self.run.as_mut(), encounter(&id)) {
            run.clear(id);
        }
    }

    #[func]
    fn is_cleared(&self, id: GString) -> bool {
        match (self.run.as_ref(), encounter(&id)) {
            (Some(run), Some(id)) => run.is_cleared(id),
            _ => false,
        }
    }

    /// An enemy of `archetype` died at `level`: pays its experience, and a new
    /// level fills Health and Mana.
    #[func]
    fn actor_fell(&mut self, archetype: GString, level: f64) {
        let Some(player) = self.player() else {
            return;
        };
        let Some(xp) = reward(&archetype.to_string(), level) else {
            return;
        };
        let Some(asc) = player.get_node_or_null("ASC").map(Asc) else {
            return;
        };
        if xp == 0 || asc.has_tag("State.Dead") {
            return;
        }
        let held = asc.attribute("Level");
        if ranks::gain_experience(&asc, xp) {
            let total = asc.attribute("Experience");
            godot_print!("combat: {xp} XP for {archetype}, total {total}");
        }
        let reached = asc.attribute("Level");
        if reached > held {
            if !asc.apply("RefillVitals") {
                godot_error!("combat: the level {reached} did not refill");
            }
            // The level is a whole number GAS holds.
            let args = [(reached as i64).to_variant()];
            self.base_mut().emit_signal("level_gained", &args);
        }
    }

    /// A direct hit that took health: shows it.
    #[func]
    fn hit_landed(&mut self, at: Vector3, loss: f64, critical: bool, blocked: bool) {
        self.show(at, loss, critical, blocked, false);
    }

    /// The health a debuff tick took.
    #[func]
    fn report_tick(&mut self, at: Vector3, loss: f64) {
        self.show(at, loss, false, false, false);
    }

    #[func]
    fn report_refusal(&mut self, key: GString) {
        self.base_mut()
            .emit_signal("refused", &[key.to_variant()]);
    }
}

/// The experience of an enemy at `level`. An archetype with a class in the
/// `Enemy` table, by its own name or its role, is paid by that class's curve;
/// one the port adds is paid what its row says.
fn reward(archetype: &str, level: f64) -> Option<u64> {
    let Some(enemy) = super::data::enemy_of(archetype) else {
        let row = super::data::archetype(archetype)?;
        return u64::try_from(row.xp_award).ok();
    };
    let name = ["Xp_", &enemy.class].concat();
    let Some(curve) = crate::data::curve::row(&name) else {
        godot_error!("combat: Curve has no row {name}");
        return None;
    };
    let found = curve
        .values
        .get(level.max(0.0) as usize)
        .or_else(|| curve.values.last());
    // Experience is counted in whole points.
    found.map(|xp| *xp as u64)
}

impl CombatSession {
    fn show(&mut self, at: Vector3, amount: f64, critical: bool, blocked: bool, heal: bool) {
        let args = [
            at.to_variant(),
            amount.to_variant(),
            critical.to_variant(),
            blocked.to_variant(),
            heal.to_variant(),
        ];
        self.base_mut().emit_signal("hit", &args);
    }
}
