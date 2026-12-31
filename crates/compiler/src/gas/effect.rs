//! One row of the `Effect` table, written with everything the other tables say
//! of it: its timing, changes, execution, components, stacking and cues.

use super::changes::modifier;
use super::parts::Parts;
use super::{Rows, stacking};
use crate::emit::quoted;
use crate::rows::{decimal, float, has, text, whole, yes};
use visual::semantic::{Row, Structure};

/// What the rows of an effect may name, and what the tables beside it say.
pub(super) struct Said<'a> {
    pub changes: &'a Option<(Rows<'a>, &'a str)>,
    pub parts: &'a Parts<'a>,
}

/// The turns of an effect: 1 or more for a turn-based one, none for the rest.
fn turns_of(structure: &Structure, row: &Row, turn_based: bool) -> Result<u32, &'static str> {
    let turns = if has(structure, "Turns") {
        whole(
            structure,
            &row.value,
            "Turns",
            "Turns of an effect is a whole number.",
        )?
    } else {
        0
    };
    let turns = u32::try_from(turns)
        .map_err(|_| "Turns of an effect are a whole number of turns, zero or more.")?;
    if turn_based && turns == 0 {
        return Err("A turn-based effect (policy 3) needs Turns of 1 or more.");
    }
    if !turn_based && turns != 0 {
        return Err("Turns are only for a turn-based effect (policy 3).");
    }
    Ok(turns)
}

/// The statement that lets whoever applies the effect set its duration, under
/// the tag of `DurationCaller`; `Duration` stands when nothing brings one.
/// Empty when the column is absent or empty.
fn called_duration(
    structure: &Structure,
    row: &Row,
    (policy, duration): (&str, f64),
) -> Result<String, &'static str> {
    if !has(structure, "DurationCaller") {
        return Ok(String::new());
    }
    let wrong = "DurationCaller of an effect is text.";
    let tag = text(structure, &row.value, "DurationCaller", wrong)?;
    if tag.is_empty() {
        return Ok(String::new());
    }
    if policy != "Duration" {
        return Err("DurationCaller is only for an effect with a duration (policy 1).");
    }
    Ok(by_caller("duration_magnitude", tag, duration))
}

/// The statement that reads `magnitude` from the caller under `tag`.
fn by_caller(magnitude: &str, tag: &str, otherwise: f64) -> String {
    [
        "    effect.",
        magnitude,
        " = Some(gas_core::magnitudes::Magnitude::SetByCaller(gas_core::magnitudes::SetByCaller { tag: table.find(",
        &quoted(tag),
        ")?, default: ",
        &decimal(otherwise),
        ", required: false }));\n",
    ]
    .concat()
}

/// The statements of the optional columns of a period: whether it also runs
/// when the effect is applied, and whether whoever applies it sets how long it
/// is under the tag of `PeriodCaller`, with `Period` when nothing brings one.
fn of_the_period(structure: &Structure, row: &Row, period: f64) -> Result<String, &'static str> {
    let mut out = String::new();
    let wrong = "ExecuteOnApplication of an effect is true or false.";
    if has(structure, "ExecuteOnApplication")
        && yes(structure, &row.value, "ExecuteOnApplication", wrong)?
    {
        if period <= 0.0 {
            return Err("ExecuteOnApplication needs a Period above 0.");
        }
        out.push_str("    effect.execute_on_application = true;\n");
    }
    if has(structure, "PeriodCaller") {
        let wrong = "PeriodCaller of an effect is text.";
        let tag = text(structure, &row.value, "PeriodCaller", wrong)?;
        if !tag.is_empty() {
            if period <= 0.0 {
                return Err("PeriodCaller needs a Period above 0, used when nothing brings one.");
            }
            out.push_str(&by_caller("period_magnitude", tag, period));
        }
    }
    Ok(out)
}

/// The block that registers the effect of `row`.
pub(super) fn effect(
    structure: &Structure,
    row: &Row,
    said: &Said<'_>,
) -> Result<String, &'static str> {
    let wrong = "A field of an effect has the wrong kind of value.";
    let policy = match whole(structure, &row.value, "Policy", wrong)? {
        0 => "Instant",
        1 => "Duration",
        2 => "Infinite",
        3 => "TurnBased",
        _ => {
            return Err(
                "Policy of an effect is 0 (instant), 1 (duration), 2 (infinite) or 3 (turns).",
            );
        }
    };
    let lasting = policy != "Instant";
    let turns = turns_of(structure, row, policy == "TurnBased")?;
    let mut out = String::new();
    let mut periodic = false;
    for (field, line) in [("Duration", "duration"), ("Period", "period")] {
        let value = float(structure, &row.value, field, wrong)?;
        if value < 0.0 {
            return Err("A time of an effect is zero or a number of seconds.");
        }
        if value > 0.0 {
            if turns > 0 && field == "Duration" {
                return Err("A turn-based effect is timed by Turns, not by Duration.");
            }
            periodic |= field == "Period";
            out.push_str(&["    effect.", line, " = ", &decimal(value), ";\n"].concat());
        }
    }
    if turns > 0 {
        out.push_str(&["    effect.turns = ", &turns.to_string(), ";\n"].concat());
    }
    let duration = float(structure, &row.value, "Duration", wrong)?;
    out.push_str(&called_duration(structure, row, (policy, duration))?);
    let period = float(structure, &row.value, "Period", wrong)?;
    out.push_str(&of_the_period(structure, row, period)?);
    if let Some((held, _)) = said.changes {
        for change in held.rows {
            let owner = text(held.structure, &change.value, "Effect", wrong)?;
            if owner == &*row.name {
                out.push_str(&modifier(held.structure, change)?);
            }
        }
    }
    let grants = text(structure, &row.value, "Grants", wrong)?;
    let execution = if has(structure, "Execution") {
        text(structure, &row.value, "Execution", wrong)?
    } else {
        ""
    };
    if !execution.is_empty() {
        // A lasting effect would write once for good what it undoes when it ends.
        if lasting && !periodic {
            return Err("An Execution needs an instant effect or a Period.");
        }
        out.push_str(
            &[
                "    effect.executions = vec![crate::calculations::execution(",
                &quoted(execution),
                ", table)?];\n",
            ]
            .concat(),
        );
    }
    let chance = stacking::chance(structure, row)?;
    let components = said.parts.components(&row.name, lasting, grants, chance)?;
    if !components.is_empty() {
        let held = components.join(", ");
        out.push_str(&["    effect.components = vec![", &held, "];\n"].concat());
    }
    out.push_str(&stacking::stacking(structure, row, lasting)?);
    out.push_str(&said.parts.cues(&row.name, lasting, periodic));
    let made = if out.is_empty() { "let" } else { "let mut" };
    let head = [
        "    ",
        made,
        " effect = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::",
        policy,
        ");\n",
    ]
    .concat();
    let tail = [
        "    library.effect(",
        &quoted(&row.name),
        ", effect).ok()?;\n",
    ]
    .concat();
    Ok([head, out, tail].concat())
}
