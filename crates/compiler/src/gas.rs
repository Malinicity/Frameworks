//! The attributes, tags and effects of a game: the rows of four tables, written
//! as what the game hands to the GAS library. `Attribute` rows are the numbered
//! attributes of one set (named like its table), `Tag` rows are tag names,
//! `Effect` rows are effects and `Change` rows say what an effect does to an
//! attribute. Abilities are not here: they are code, and name the effects.
//! The attributes and their bounds are written by `attributes`.

use crate::attributes::attribute_set;
use crate::dialogue::words::upper;
use crate::emit::quoted;
use crate::rows::{decimal, float, has, named, table, text, whole};
use visual::semantic::{Row, Structure, Symbols};

struct Rows<'a> {
    structure: &'a Structure,
    rows: &'a [Row],
}

fn rows<'a>(symbols: &'a Symbols, name: &str) -> Result<Option<(Rows<'a>, &'a str)>, &'static str> {
    let found = table(
        symbols,
        name,
        "A document holds one table of each kind of GAS row.",
    )?;
    Ok(found.map(|(structure, held)| {
        let set = named(symbols, held).map_or("", |name| name);
        (
            Rows {
                structure,
                rows: &held.rows,
            },
            set,
        )
    }))
}

fn plain(name: &str) -> Result<&str, &'static str> {
    if name.is_empty() {
        Err("An attribute, tag or effect needs a name.")
    } else {
        Ok(name)
    }
}

fn known(names: &[&str], name: &str, lacks: &'static str) -> Result<(), &'static str> {
    names.contains(&name).then_some(()).ok_or(lacks)
}

pub fn gas(symbols: &Symbols) -> Result<Option<String>, &'static str> {
    let (attributes, tags, effects, changes) = (
        rows(symbols, "Attribute")?,
        rows(symbols, "Tag")?,
        rows(symbols, "Effect")?,
        rows(symbols, "Change")?,
    );
    if attributes.is_none() && tags.is_none() && effects.is_none() && changes.is_none() {
        return Ok(None);
    }
    let empty = |held: &Option<(Rows<'_>, &str)>| {
        held.as_ref().is_none_or(|(rows, _)| rows.rows.is_empty())
    };
    if empty(&attributes) && empty(&tags) && empty(&effects) {
        return Ok(None);
    }
    let mut out = String::new();
    let mut names = Vec::new();
    if let Some((held, _)) = &attributes {
        for (at, row) in held.rows.iter().enumerate() {
            names.push(plain(&row.name)?);
            out.push_str(
                &[
                    "pub const ",
                    &upper(&row.name),
                    ": gas_core::identity::AttributeId = gas_core::identity::AttributeId::new(",
                    &(at + 1).to_string(),
                    ");\n",
                ]
                .concat(),
            );
        }
    }
    let tag_names: Vec<&str> = tags
        .iter()
        .flat_map(|(held, _)| held.rows.iter().map(|row| &*row.name))
        .collect();
    out.push_str(
        "\npub fn tags(declarations: &mut gas_core::tags::TagDeclarations) -> Option<()> {\n",
    );
    for name in &tag_names {
        out.push_str(&["    declarations.add(", &quoted(plain(name)?), ").ok()?;\n"].concat());
    }
    if tag_names.is_empty() {
        out.push_str("    let _ = declarations;\n");
    }
    out.push_str("    Some(())\n}\n\n");
    if !empty(&changes) {
        out.push_str(CHANGE);
    }
    if let Some((held, _)) = &changes
        && held
            .rows
            .iter()
            .any(|row| source_of(held.structure, row).is_ok_and(|name| !name.is_empty()))
    {
        out.push_str(SOURCED);
    }
    out.push_str(DECLARE);
    let mut body = String::new();
    if let Some((held, set)) = &attributes {
        body.push_str(&attribute_set(held.structure, held.rows, set)?);
    }
    let effect_names: Vec<&str> = effects
        .iter()
        .flat_map(|(held, _)| held.rows.iter().map(|row| &*row.name))
        .collect();
    for row in effects
        .iter()
        .flat_map(|(held, _)| held.rows.iter().map(move |row| (held.structure, row)))
    {
        let (structure, row) = row;
        body.push_str(&effect(structure, row, &changes, &names, &tag_names)?);
    }
    if let Some((held, _)) = &changes {
        for row in held.rows {
            let owner = text(
                held.structure,
                &row.value,
                "Effect",
                "Effect of a change is text.",
            )?;
            known(
                &effect_names,
                owner,
                "A change names an effect that is not in the table of effects.",
            )?;
        }
    }
    if let Some((shared, written)) =
        crate::abilities::abilities(symbols, &effect_names, &names, &tag_names)?
    {
        out = out.replacen(DECLARE, &[shared, DECLARE].concat(), 1);
        body.push_str(&written);
    }
    if !body.contains("library") {
        out.push_str("    let _ = library;\n");
    }
    if !body.contains("table.find") {
        out.push_str("    let _ = table;\n");
    }
    out.push_str(&body);
    out.push_str("    Some(())\n}\n");
    Ok(Some(out))
}

const CHANGE: &str = "fn change(attribute: gas_core::identity::AttributeId, operation: gas_core::attributes::ModifierOp, amount: f64) -> gas_core::effects::Modifier {
    gas_core::effects::Modifier {
        attribute: gas_core::attributes::AttributeRef { set: None, attribute },
        operation,
        magnitude: gas_core::magnitudes::Magnitude::Scalable(gas_core::magnitudes::Scalable::flat(amount)),
        channel: 0,
        source_requirements: gas_core::tags::TagQuery::default(),
        target_requirements: gas_core::tags::TagQuery::default(),
    }
}
";

/// A change read from an attribute of the source, taken when the effect is made:
/// `coefficient * attribute + amount`.
const SOURCED: &str = "fn sourced(attribute: gas_core::identity::AttributeId, operation: gas_core::attributes::ModifierOp, source: gas_core::identity::AttributeId, coefficient: f64, amount: f64) -> gas_core::effects::Modifier {
    let magnitude = gas_core::magnitudes::Magnitude::AttributeBased(Box::new(gas_core::magnitudes::AttributeBased {
        capture: gas_core::effects::CaptureDefinition {
            actor: gas_core::effects::CaptureActor::Source,
            attribute: gas_core::attributes::AttributeRef { set: None, attribute: source },
            value: gas_core::effects::CaptureValue::Current,
            policy: gas_core::effects::CapturePolicy::Snapshot,
        },
        calculation: gas_core::magnitudes::Calculation::Magnitude,
        shape: gas_core::magnitudes::Shape {
            coefficient: Some(gas_core::magnitudes::Scalable::flat(coefficient)),
            pre_add: None,
            post_add: Some(gas_core::magnitudes::Scalable::flat(amount)),
        },
        curve: None,
        source_requirements: gas_core::tags::TagQuery::default(),
        target_requirements: gas_core::tags::TagQuery::default(),
    }));
    gas_core::effects::Modifier { magnitude, ..change(attribute, operation, 0.0) }
}
";

/// The source attribute a change reads; empty for a flat amount.
fn source_of<'a>(structure: &'a Structure, row: &'a Row) -> Result<&'a str, &'static str> {
    if !has(structure, "SourceAttribute") {
        return Ok("");
    }
    text(
        structure,
        &row.value,
        "SourceAttribute",
        "SourceAttribute of a change is text.",
    )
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

/// The line that adds what one row of `Change` does.
fn modifier(structure: &Structure, row: &Row, attributes: &[&str]) -> Result<String, &'static str> {
    let wrong = "A field of a change has the wrong kind of value.";
    let name = text(structure, &row.value, "Attribute", wrong)?;
    known(
        attributes,
        name,
        "A change names an attribute that is not in the table of attributes.",
    )?;
    let operation = match whole(structure, &row.value, "Operation", wrong)? {
        0 => "Add",
        1 => "Multiply",
        2 => "Divide",
        3 => "Override",
        _ => {
            return Err(
                "Operation of a change is 0 (add), 1 (multiply), 2 (divide) or 3 (override).",
            );
        }
    };
    let amount = decimal(float(structure, &row.value, "Amount", wrong)?);
    let operation = ["gas_core::attributes::ModifierOp::", operation].concat();
    let source = source_of(structure, row)?;
    if source.is_empty() {
        return Ok([
            "    effect.modifiers.push(change(",
            &upper(name),
            ", ",
            &operation,
            ", ",
            &amount,
            "));\n",
        ]
        .concat());
    }
    known(
        attributes,
        source,
        "A change reads a source attribute that is not in the table of attributes.",
    )?;
    let coefficient = if has(structure, "Coefficient") {
        float(structure, &row.value, "Coefficient", wrong)?
    } else {
        1.0
    };
    if coefficient == 0.0 {
        return Err("A change with a SourceAttribute needs a Coefficient other than 0.");
    }
    Ok([
        "    effect.modifiers.push(sourced(",
        &upper(name),
        ", ",
        &operation,
        ", ",
        &upper(source),
        ", ",
        &decimal(coefficient),
        ", ",
        &amount,
        "));\n",
    ]
    .concat())
}

const DECLARE: &str = "pub fn declare(library: &mut gas_core::library::Library, table: &gas_core::tags::TagTable) -> Option<()> {
";

fn effect(
    structure: &Structure,
    row: &Row,
    changes: &Option<(Rows<'_>, &str)>,
    attributes: &[&str],
    tags: &[&str],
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
    let turns = turns_of(structure, row, policy == "TurnBased")?;
    let mut out = String::new();
    for (field, line) in [("Duration", "duration"), ("Period", "period")] {
        let value = float(structure, &row.value, field, wrong)?;
        if value < 0.0 {
            return Err("A time of an effect is zero or a number of seconds.");
        }
        if value > 0.0 {
            if turns > 0 && field == "Duration" {
                return Err("A turn-based effect is timed by Turns, not by Duration.");
            }
            out.push_str(&["    effect.", line, " = ", &decimal(value), ";\n"].concat());
        }
    }
    if turns > 0 {
        out.push_str(&["    effect.turns = ", &turns.to_string(), ";\n"].concat());
    }
    if let Some((held, _)) = changes {
        for change in held.rows {
            let owner = text(held.structure, &change.value, "Effect", wrong)?;
            if owner == &*row.name {
                out.push_str(&modifier(held.structure, change, attributes)?);
            }
        }
    }
    let grants = text(structure, &row.value, "Grants", wrong)?;
    if !grants.is_empty() {
        known(
            tags,
            grants,
            "An effect grants a tag that is not in the table of tags.",
        )?;
        out.push_str(&["    effect.components = vec![gas_core::effects::Component::TargetTags(vec![table.find(", &quoted(grants), ")?])];\n"].concat());
    }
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
