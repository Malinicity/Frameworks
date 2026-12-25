//! What an item grants when it is worn or drunk.

use super::{Tables, ability, effect, field, known, list, names, one, tag};
use crate::dialogue::words::upper;
use crate::emit::quoted;
use crate::rows::{Rows, float, whole};

/// The kit core drops a worn effect that does not stay until taken away: a row of
/// the table of effects says whether it does.
fn lasting(effects: Option<&Rows<'_>>, name: &str) -> Result<(), &'static str> {
    let wrong = "A field of an effect has the wrong kind of value.";
    if let Some(held) = effects {
        for row in held.rows.iter().filter(|row| *row.name == *name) {
            let infinite = whole(held.structure, &row.value, "Policy", wrong)? == 2;
            if !infinite || float(held.structure, &row.value, "Period", wrong)? > 0.0 {
                return Err("A kit's effect is worn: it needs Policy 2 (infinite) and no Period.");
            }
        }
    }
    Ok(())
}

/// The kit core also drops what it cannot wear among what is declared by hand, which
/// is only seen as the game builds its content: that then fails. Written apart from
/// the kits, whose text is part of what a save is signed with.
pub(super) fn kept(held: &Tables<'_>) -> Result<String, &'static str> {
    let mut out = String::new();
    let Some(kits) = held.kits.as_ref() else {
        return Ok(out);
    };
    for at in 0..kits.rows.len() {
        let power = held.effects.is_none() && !field(kits, at, "Effect")?.is_empty();
        let spell = held.abilities.is_none() && !field(kits, at, "Ability")?.is_empty();
        if power || spell {
            out.push_str(&["    kits.get(", &upper(field(kits, at, "Item")?), ")?;\n"].concat());
        }
    }
    Ok(out)
}

pub(super) fn kits(held: &Tables<'_>) -> Result<String, &'static str> {
    let item_names = names(&held.items);
    let Some(kits) = held.kits.as_ref().filter(|kits| !kits.rows.is_empty()) else {
        return Ok(String::from(
            "    let kits = inventory_core::equipment::Kits::new();\n",
        ));
    };
    let mut out = String::from("    let mut kits = inventory_core::equipment::Kits::new();\n");
    let mut taken = Vec::new();
    for at in 0..kits.rows.len() {
        let item = field(kits, at, "Item")?;
        known(
            &item_names,
            item,
            "A kit names an item that is not in the table of items.",
        )?;
        if item.is_empty() {
            return Err("A kit needs the item it belongs to.");
        }
        if taken.contains(&item) {
            return Err("An item has only one kit.");
        }
        taken.push(item);
        let source = field(kits, at, "Source")?;
        let source = if source.is_empty() { item } else { source };
        let (needs, grants) = (field(kits, at, "Requires")?, field(kits, at, "Tag")?);
        let (power, spell) = (field(kits, at, "Effect")?, field(kits, at, "Ability")?);
        let drunk = field(kits, at, "Consume")?;
        for name in [needs, grants] {
            held.listed(
                &held.tags,
                name,
                "A kit names a tag that is not in the table of tags.",
            )?;
        }
        for name in [power, drunk] {
            held.listed(
                &held.effects,
                name,
                "A kit names an effect that is not in the table of effects.",
            )?;
        }
        held.listed(
            &held.abilities,
            spell,
            "A kit names an ability that is not in the table of abilities.",
        )?;
        lasting(held.effects.as_ref(), power)?;
        let requirement = if needs.is_empty() {
            String::from("gas_core::tags::TagQuery::default()")
        } else {
            [
                "gas_core::tags::TagQuery::new(gas_core::tags::TagQueryExpression {\n                operator: gas_core::tags::Operator::AllOf,\n                tags: vec![",
                &tag(needs),
                "],\n                expressions: Vec::new(),\n            })",
            ]
            .concat()
        };
        let consume = if drunk.is_empty() {
            String::from("None")
        } else {
            [
                "Some(inventory_core::equipment::Consume::Effect(",
                &effect(drunk),
                "))",
            ]
            .concat()
        };
        out.push_str(
            &[
                "    kits.set(\n        ",
                &upper(item),
                ",\n        inventory_core::equipment::Kit {\n            source: std::rc::Rc::from(",
                &quoted(source),
                "),\n            requirement: ",
                &requirement,
                ",\n            tags: ",
                &list(&one(grants, tag)),
                ",\n            abilities: ",
                &list(&one(spell, ability)),
                ",\n            effects: ",
                &list(&one(power, effect)),
                ",\n            state_tags: Vec::new(),\n            consume: ",
                &consume,
                ",\n        },\n    );\n",
            ]
            .concat(),
        );
    }
    Ok(out)
}
