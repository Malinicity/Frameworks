//! What a document declares for the game, as one line each: the rows of the
//! attribute, tag, effect, change, ability and cue tables, for a browser to show.

use crate::abilities::price::by_level;
use crate::rows::{float, has, table, text, whole};
use visual::semantic::Symbols;

const POLICIES: [&str; 4] = ["instant", "duration", "infinite", "turn-based"];
const OPERATIONS: [&str; 4] = ["add", "multiply", "divide", "override"];

/// A number the way a person writes it: `100`, not `100.0`.
fn shown(value: f64) -> String {
    value.to_string()
}

/// The rows of the table of structure `name`, each as a line made by `line`.
fn lines(
    symbols: &Symbols,
    name: &str,
    line: impl Fn(&visual::semantic::Structure, &visual::semantic::Row) -> Option<String>,
) -> Vec<String> {
    let Ok(Some((structure, held))) = table(symbols, name, "") else {
        return Vec::new();
    };
    held.rows
        .iter()
        .filter_map(|row| line(structure, row))
        .collect()
}

/// Every attribute, tag, effect and change the document declares, in that order.
pub fn browse(symbols: &Symbols) -> Vec<String> {
    let mut out = lines(symbols, "Attribute", |structure, row| {
        let base = float(structure, &row.value, "Base", "").ok()?;
        Some(["Attribute  ", &row.name, "  ·  base ", &shown(base)].concat())
    });
    out.extend(lines(symbols, "Tag", |_, row| {
        Some(["Tag  ", &row.name].concat())
    }));
    out.extend(lines(symbols, "Effect", |structure, row| {
        let policy = whole(structure, &row.value, "Policy", "").ok()?;
        let policy = POLICIES.get(usize::try_from(policy).ok()?)?;
        let mut line = ["Effect  ", &row.name, "  ·  ", policy].concat();
        let duration = float(structure, &row.value, "Duration", "").ok()?;
        let period = float(structure, &row.value, "Period", "").ok()?;
        let turn_based = *policy == "turn-based";
        if turn_based && has(structure, "Turns") {
            let turns = whole(structure, &row.value, "Turns", "").ok()?;
            line.push_str(&[", ", &turns.to_string(), " turns"].concat());
        } else if duration > 0.0 {
            line.push_str(&[" ", &shown(duration), " s"].concat());
        }
        if period > 0.0 && turn_based {
            line.push_str(", ticks each turn");
        } else if period > 0.0 {
            line.push_str(&[", every ", &shown(period), " s"].concat());
        }
        let grants = text(structure, &row.value, "Grants", "").ok()?;
        if !grants.is_empty() {
            line.push_str(&["  ·  grants ", grants].concat());
        }
        Some(line)
    }));
    out.extend(lines(symbols, "Change", |structure, row| {
        let effect = text(structure, &row.value, "Effect", "").ok()?;
        let attribute = text(structure, &row.value, "Attribute", "").ok()?;
        let operation = whole(structure, &row.value, "Operation", "").ok()?;
        let operation = OPERATIONS.get(usize::try_from(operation).ok()?)?;
        let amount = float(structure, &row.value, "Amount", "").ok()?;
        let mut line = ["Change  ", effect, "  ·  ", attribute, " ", operation, " "].concat();
        let source = if has(structure, "SourceAttribute") {
            text(structure, &row.value, "SourceAttribute", "").ok()?
        } else {
            ""
        };
        let caller = if has(structure, "Caller") {
            text(structure, &row.value, "Caller", "").ok()?
        } else {
            ""
        };
        let read = if !caller.is_empty() { caller } else { source };
        if !read.is_empty() {
            let coefficient = if has(structure, "Coefficient") {
                float(structure, &row.value, "Coefficient", "").ok()?
            } else {
                1.0
            };
            let from = if caller.is_empty() {
                " × source "
            } else {
                " × number "
            };
            let then = if caller.is_empty() { " + " } else { ", else " };
            line.push_str(&[&shown(coefficient), from, read, then].concat());
        }
        line.push_str(&shown(amount));
        Some(line)
    }));
    out.extend(lines(symbols, "Ability", |structure, row| {
        let effect = text(structure, &row.value, "Effect", "").ok()?;
        let target = whole(structure, &row.value, "Target", "").ok()?;
        let who = if target == 1 {
            "the target"
        } else {
            "its owner"
        };
        let mut line = ["Ability  ", &row.name, "  ·  applies ", effect, " to ", who].concat();
        let listed = |field| {
            let values = by_level(structure, &row.value, field).ok()?;
            let written: Vec<String> = values.iter().map(|&value| shown(value)).collect();
            Some(written.join("/"))
        };
        let cost = text(structure, &row.value, "Cost", "").ok()?;
        if !cost.is_empty() {
            let levels = listed("CostByLevel")?;
            if levels.is_empty() {
                let amount = float(structure, &row.value, "CostAmount", "").ok()?;
                line.push_str(&["  ·  costs ", &shown(amount), " ", cost].concat());
            } else {
                line.push_str(&["  ·  costs ", &levels, " ", cost, " by level"].concat());
            }
        }
        let levels = listed("CooldownByLevel")?;
        let cooldown = float(structure, &row.value, "Cooldown", "").ok()?;
        if !levels.is_empty() {
            line.push_str(&["  ·  cooldown ", &levels, " s by level"].concat());
        } else if cooldown > 0.0 {
            line.push_str(&["  ·  cooldown ", &shown(cooldown), " s"].concat());
        }
        if has(structure, "CooldownTurns") {
            let turns = whole(structure, &row.value, "CooldownTurns", "").ok()?;
            if turns > 0 {
                line.push_str(&["  ·  cooldown ", &turns.to_string(), " turns"].concat());
            }
        }
        Some(line)
    }));
    out.extend(lines(symbols, "Cue", |structure, row| {
        let tag = text(structure, &row.value, "Tag", "").ok()?;
        let scene = text(structure, &row.value, "Scene", "").ok()?;
        Some(["Cue      ", tag, "  ·  plays ", scene].concat())
    }));
    out
}
