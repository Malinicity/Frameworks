//! Learned ranks and experience, which live only in GAS. A rank is the level a
//! family is granted at by its `Learn<row>` effect, and GAS answers it back.
//! Experience and level follow the `LevelAward` rows.

use godot::global::godot_error;
use godot::prelude::*;

use super::asc::Asc;

/// The ranks a spell or passive has; `None` for a row that is not learned.
fn most(row: &str) -> Option<usize> {
    crate::modules::loadout::kind(row).map(|_| crate::modules::loadout::gates(row).len())
}

/// The ability a learned row is granted as. A passive's holder carries the
/// `Passive` suffix.
fn ability(row: &str) -> String {
    match crate::modules::loadout::kind(row) {
        Some(crate::modules::loadout::Kind::Passive) => [row, "Passive"].concat(),
        _ => row.into(),
    }
}

/// The learned rank of a spell or passive; 0 when it is not learned.
pub fn rank(asc: &Asc, row: &str) -> u8 {
    if most(row).is_none() {
        return 0;
    }
    asc.ability_level(&ability(row))
}

/// Learns `row` at `rank`, or forgets it with 0. A running cooldown stays.
pub fn set_rank(asc: &Asc, row: &str, rank: u8) -> bool {
    let Some(most) = most(row) else {
        godot_error!("combat: {row} is not a row that is learned");
        return false;
    };
    if usize::from(rank) > most {
        godot_error!("combat: {row} has no rank {rank}");
        return false;
    }
    if self::rank(asc, row) == rank {
        return true;
    }
    let effect = format!("Learn{row}");
    asc.remove(&effect);
    if rank > 0 && !asc.apply_at(&effect, f64::from(rank)) {
        godot_error!("combat: {effect} was refused");
    }
    self::rank(asc, row) == rank
}

/// Adds experience, which has no end as in Unreal, and sets the level it
/// reaches.
pub fn gain_experience(asc: &Asc, amount: u64) -> bool {
    if crate::modules::loadout::max_level() == 0 {
        godot_error!("combat: LevelAward has no level");
        return false;
    }
    let total = asc.attribute("Experience") + amount as f64;
    let mut values = Dictionary::<StringName, f64>::new();
    values.set(&StringName::from("Caller.Value.Experience"), total);
    if !asc.apply_with_values("SetExperience", &values) || asc.attribute("Experience") != total {
        godot_error!("combat: the experience {total} was not set");
        return false;
    }
    // Row N is level N.
    let level = crate::modules::loadout::level_for(total as i64) as f64;
    if level <= asc.attribute("Level") {
        return true;
    }
    let set = asc.apply_to(asc, "SetLevel", Some(("Caller.Value.Level", level)));
    if !set || asc.attribute("Level") != level {
        godot_error!("combat: the level {level} was not set");
        return false;
    }
    true
}
