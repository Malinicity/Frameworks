//! The attributes, tags and effects of a game: the rows of four tables, written
//! as what the game hands to the GAS library. `Attribute` rows are the numbered
//! attributes of one set (named like its table), `Tag` rows are tag names,
//! `Effect` rows are effects and `Change` rows say what an effect does to an
//! attribute. Abilities are not here: they are code, and name the effects.

use crate::dialogue::words::upper;
use crate::emit::quoted;
use crate::rows::{decimal, float, named, table, text, whole, yes};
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
    out.push_str("    Some(())\n}\n\n");
    if !empty(&changes) {
        out.push_str(CHANGE);
    }
    out.push_str(DECLARE);
    let mut body = String::new();
    if let Some((held, set)) = &attributes {
        body.push_str(&attribute_set(held, set)?);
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

const DECLARE: &str = "pub fn declare(library: &mut gas_core::library::Library, table: &gas_core::tags::TagTable) -> Option<()> {
";

fn attribute_set(held: &Rows<'_>, set: &str) -> Result<String, &'static str> {
    let wrong = "An attribute has a base number and says whether it is meta.";
    let mut out = String::new();
    let mut declared = String::new();
    for row in held.rows {
        let id = upper(&row.name);
        let base = decimal(float(held.structure, &row.value, "Base", wrong)?);
        let meta = yes(held.structure, &row.value, "Meta", wrong)?;
        out.push_str(
            &[
                "    library.attribute(",
                &quoted(&row.name),
                ", ",
                &id,
                ").ok()?;\n",
            ]
            .concat(),
        );
        declared.push_str(
            &[
                "            gas_core::attributes::AttributeDeclaration { id: ",
                &id,
                ", base: ",
                &base,
                ", meta: ",
                if meta { "true" } else { "false" },
                " },\n",
            ]
            .concat(),
        );
    }
    if held.rows.is_empty() {
        return Ok(out);
    }
    out.push_str("    #[derive(Debug)]\n    struct Free;\n    impl gas_core::attributes::AttributeRules for Free {}\n");
    out.push_str(
        &[
            "    let set = gas_core::attributes::SetDefinition {\n",
            "        name: gas_core::attributes::SetId::new(1),\n",
            "        attributes: vec![\n",
            &declared,
            "        ],\n",
            "        rules: std::rc::Rc::new(Free),\n    };\n",
            "    library.set(",
            &quoted(plain(set)?),
            ", set.into()).ok()?;\n",
        ]
        .concat(),
    );
    Ok(out)
}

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
        _ => return Err("Policy of an effect is 0 (instant), 1 (duration) or 2 (infinite)."),
    };
    let mut out = String::new();
    for (field, line) in [("Duration", "duration"), ("Period", "period")] {
        let value = float(structure, &row.value, field, wrong)?;
        if value < 0.0 {
            return Err("A time of an effect is zero or a number of seconds.");
        }
        if value > 0.0 {
            out.push_str(&["    effect.", line, " = ", &decimal(value), ";\n"].concat());
        }
    }
    if let Some((held, _)) = changes {
        for change in held.rows {
            let owner = text(held.structure, &change.value, "Effect", wrong)?;
            if owner != &*row.name {
                continue;
            }
            let name = text(held.structure, &change.value, "Attribute", wrong)?;
            known(
                attributes,
                name,
                "A change names an attribute that is not in the table of attributes.",
            )?;
            let operation = match whole(held.structure, &change.value, "Operation", wrong)? {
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
            let amount = decimal(float(held.structure, &change.value, "Amount", wrong)?);
            out.push_str(
                &[
                    "    effect.modifiers.push(change(",
                    &upper(name),
                    ", gas_core::attributes::ModifierOp::",
                    operation,
                    ", ",
                    &amount,
                    "));\n",
                ]
                .concat(),
            );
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
