//! What a row of the `Ability` table pays and how long it cools down: one number for every
//! level of the grant, or a list with one entry for each level from 1.

use super::WRONG;
use crate::emit::quoted;
use crate::relations::lacks;
use crate::rows::{decimal, float, has, said, text, whole};
use visual::graph::Literal;
use visual::semantic::{Row, Structure};

/// The numbers a column by level lists: none when the table has no such column, or the row
/// leaves it empty.
pub(crate) fn by_level(
    structure: &Structure,
    row: &Literal,
    field: &str,
) -> Result<Vec<f64>, &'static str> {
    if !has(structure, field) {
        return Ok(Vec::new());
    }
    let Literal::List { items, .. } = said(structure, row, field)? else {
        return Err(WRONG);
    };
    items
        .iter()
        .map(|item| match item {
            Literal::Float(value) => Ok(value.get()),
            _ => Err(WRONG),
        })
        .collect()
}

/// The list as the generated code hands it to `Scalable::by_level`.
fn entries(values: &[f64]) -> String {
    let held: Vec<String> = values.iter().map(|&value| decimal(value)).collect();
    ["by_level(&[", &held.join(", "), "])"].concat()
}

/// Write the cost of the definition `made`, when the row names an attribute to pay with.
pub(super) fn cost(structure: &Structure, row: &Row, out: &mut String) -> Result<(), &'static str> {
    let listed = by_level(structure, &row.value, "CostByLevel")?;
    let cost = text(structure, &row.value, "Cost", WRONG)?;
    if cost.is_empty() {
        return if listed.is_empty() {
            Ok(())
        } else {
            Err("An ability with CostByLevel needs a Cost that names the attribute it pays with.")
        };
    }
    let amount = float(structure, &row.value, "CostAmount", WRONG)?;
    let amount = if listed.is_empty() {
        ["flat(", &decimal(amount), ")"].concat()
    } else if amount != 0.0 {
        return Err("An ability gives its cost by CostAmount or by CostByLevel, not both.");
    } else if listed.iter().any(|&entry| entry < 0.0) {
        return Err("Each entry of CostByLevel is zero or more.");
    } else {
        entries(&listed)
    };
    out.push_str(&[
        "        made.costs = vec![gas_core::world::Cost {\n            mode: gas_core::world::CostMode::Absolute,\n            target: ",
        &crate::dialogue::words::upper(cost),
        ",\n            reference: None,\n            amount: gas_core::magnitudes::Scalable::",
        &amount,
        ",\n        }];\n",
    ]
    .concat());
    Ok(())
}

/// Write the cooldown of the definition `made`, when the row has one in seconds or in turns.
pub(super) fn cooldown(
    structure: &Structure,
    row: &Row,
    out: &mut String,
) -> Result<(), &'static str> {
    let listed = by_level(structure, &row.value, "CooldownByLevel")?;
    let seconds = float(structure, &row.value, "Cooldown", WRONG)?;
    if seconds < 0.0 {
        return Err("The cooldown of an ability is zero or a number of seconds.");
    }
    if !listed.is_empty() && seconds != 0.0 {
        return Err("An ability gives its cooldown by Cooldown or by CooldownByLevel, not both.");
    }
    if listed.iter().any(|&entry| entry <= 0.0) {
        return Err("Each entry of CooldownByLevel is a number of seconds above 0.");
    }
    let turns = if has(structure, "CooldownTurns") {
        whole(structure, &row.value, "CooldownTurns", WRONG)?
    } else {
        0
    };
    let turns = u32::try_from(turns)
        .map_err(|_| "The cooldown of an ability in turns is zero or a whole number of turns.")?;
    if turns > 0 && (seconds > 0.0 || !listed.is_empty()) {
        return Err(
            "An ability cools down in seconds (Cooldown, CooldownByLevel) or in turns (CooldownTurns), not both.",
        );
    }
    let lasts = if turns > 0 {
        ["TurnBased);\n        cooldown.turns = ", &turns.to_string()].concat()
    } else if let Some(&first) = listed.first() {
        // The core asks a cooldown for a duration above 0; the magnitude then gives the one
        // of the level it is applied at.
        [
            "Duration);\n        cooldown.duration = ",
            &decimal(first),
            ";\n        cooldown.duration_magnitude = Some(gas_core::magnitudes::Magnitude::Scalable(gas_core::magnitudes::Scalable::",
            &entries(&listed),
            "))",
        ]
        .concat()
    } else if seconds > 0.0 {
        [
            "Duration);\n        cooldown.duration = ",
            &decimal(seconds),
        ]
        .concat()
    } else {
        return Ok(());
    };
    let tag = text(structure, &row.value, "CooldownTag", WRONG)?;
    if tag.is_empty() {
        return Err(lacks("Ability", "CooldownTag"));
    }
    out.push_str(&[
        "        let mut cooldown = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::",
        &lasts,
        ";\n        cooldown.components = vec![gas_core::effects::Component::TargetTags(vec![table.find(",
        &quoted(tag),
        ")?])];\n        made.cooldown_effect = Some(std::rc::Rc::new(cooldown));\n",
    ]
    .concat());
    Ok(())
}
