//! The balance rows as combat reads them, through `crate::data`. Nothing is
//! kept here that a table does not say.

use godot::global::godot_error;

use crate::data::{ActionMotionRow, ArchetypeRow, CombatRuleRow, EnemyRow, PlayRuleRow};

/// The row of a table of rules that has only one.
fn only<Row>(names: &[&str], row: fn(&str) -> Option<Row>, table: &str) -> Option<Row> {
    let found = names.first().and_then(|name| row(name));
    if found.is_none() {
        godot_error!("combat: the table {table} has no row");
    }
    found
}

pub fn combat_rule() -> Option<CombatRuleRow> {
    use crate::data::combat_rule::{names, row};
    only(names(), row, "CombatRule")
}

pub fn play_rule() -> Option<PlayRuleRow> {
    use crate::data::play_rule::{names, row};
    only(names(), row, "PlayRule")
}

pub fn archetype(name: &str) -> Option<ArchetypeRow> {
    let found = crate::data::archetype::row(name);
    if found.is_none() {
        godot_error!("combat: Archetype has no row {name}");
    }
    found
}

/// The Unreal enemy an archetype stands for: the name of the row of the `Enemy`
/// table with its name, else of the first with its role.
pub fn enemy_name_of(name: &str) -> Option<String> {
    let role = archetype(name)?.role;
    if crate::data::enemy::row(name).is_some() {
        return Some(name.to_owned());
    }
    crate::data::enemy::names()
        .iter()
        .find(|other| crate::data::enemy::row(other).is_some_and(|enemy| enemy.role == role))
        .map(|other| other.to_string())
}

/// The row [`enemy_name_of`] names.
pub fn enemy_of(name: &str) -> Option<EnemyRow> {
    crate::data::enemy::row(&enemy_name_of(name)?)
}

/// A row of the `Constant` table.
pub fn constant(name: &str) -> Option<f64> {
    let found = crate::data::constant::row(name);
    if found.is_none() {
        godot_error!("combat: Constant has no row {name}");
    }
    found.map(|row| row.value)
}

/// One `ActionMotion` row at one rank.
#[derive(Clone, Debug)]
pub struct Motion {
    pub row: ActionMotionRow,
    /// The `Spell` row, when the action is a spell.
    pub spell: Option<crate::data::SpellRow>,
    rank: u8,
}

impl Motion {
    pub fn new(action: &str, rank: u8) -> Option<Self> {
        let found = crate::data::action_motion::row(action);
        if found.is_none() {
            godot_error!("combat: ActionMotion has no row {action}");
        }
        found.map(|row| Self {
            row,
            spell: None,
            rank,
        })
    }

    /// The entry of this rank in a list by rank; the last one past its end.
    fn at<Value: Copy + Default>(&self, list: &[Value]) -> Value {
        let index = usize::from(self.rank.saturating_sub(1));
        list.get(index)
            .or_else(|| list.last())
            .map_or_else(Value::default, |value| *value)
    }

    pub fn power(&self) -> f64 {
        self.at(&self.row.power)
    }

    pub fn radius(&self) -> f64 {
        self.at(&self.row.radius)
    }

    pub fn spread_degrees(&self) -> f64 {
        self.at(&self.row.spread_degrees)
    }

    pub fn count(&self) -> i64 {
        self.at(&self.row.count)
    }
}
