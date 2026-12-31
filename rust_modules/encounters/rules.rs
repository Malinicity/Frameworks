//! The rows the encounters read from `crate::data`; a missing one is told.

use godot::global::godot_error;

use crate::data::{self, EncounterRuleRow};

/// The one reader of an `Archetype` row and of the enemy it stands for.
pub use crate::modules::combat::data::{archetype, constant, enemy_of};

/// The one row of each rule table.
const RULE_ROW: &str = "Standard";

pub fn encounter_rule() -> Option<EncounterRuleRow> {
    let row = data::encounter_rule::row(RULE_ROW);
    if row.is_none() {
        godot_error!("encounters: no EncounterRule row {RULE_ROW}");
    }
    row
}
