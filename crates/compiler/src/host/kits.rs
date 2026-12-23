//! What an item grants when it is worn or drunk.

use super::{Tables, ability, effect, field, known, list, listed, one, tag};
use crate::dialogue::words::upper;
use crate::emit::quoted;

pub(super) fn kits(held: &Tables<'_>) -> Result<String, &'static str> {
    let item_names: Vec<&str> = held.items.rows.iter().map(|row| &*row.name).collect();
    let Some(kits) = held.kits.as_ref().filter(|kits| !kits.rows.is_empty()) else {
        return Ok(String::from(
            "    let kits = inventory_core::equipment::Kits::new();\n",
        ));
    };
    let mut out = String::from("    let mut kits = inventory_core::equipment::Kits::new();\n");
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
        let source = field(kits, at, "Source")?;
        let source = if source.is_empty() { item } else { source };
        let (needs, grants) = (field(kits, at, "Requires")?, field(kits, at, "Tag")?);
        let (power, spell) = (field(kits, at, "Effect")?, field(kits, at, "Ability")?);
        let drunk = field(kits, at, "Consume")?;
        for name in [needs, grants] {
            listed(
                &held.tags,
                name,
                "A kit names a tag that is not in the table of tags.",
            )?;
        }
        for name in [power, drunk] {
            listed(
                &held.effects,
                name,
                "A kit names an effect that is not in the table of effects.",
            )?;
        }
        listed(
            &held.abilities,
            spell,
            "A kit names an ability that is not in the table of abilities.",
        )?;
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
