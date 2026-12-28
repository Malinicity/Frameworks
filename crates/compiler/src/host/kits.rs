//! What an item grants when it is worn or drunk.

use super::{Tables, ability, effect, field, list, one, tag};
use crate::dialogue::words::upper;
use crate::emit::quoted;
use crate::rows::{Rows, float, has, said, whole};
use visual::graph::Literal;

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

/// What a cell of a column that a table may lack says: nothing when it is not there.
fn optional<'a>(held: &'a Rows<'_>, at: usize, name: &str) -> Result<&'a str, &'static str> {
    if has(held.structure, name) {
        field(held, at, name)
    } else {
        Ok("")
    }
}

/// An item is consumed by the one who uses it, with no event to name a target: an
/// ability that needs one would be refused every time. The item starts it, so it does not
/// start by itself: it would pay and act once when granted and again when asked.
fn on_its_user(abilities: Option<&Rows<'_>>, name: &str) -> Result<(), &'static str> {
    let wrong = "A field of an ability has the wrong kind of value.";
    if let Some(held) = abilities {
        for row in held.rows.iter().filter(|row| *row.name == *name) {
            if whole(held.structure, &row.value, "Target", wrong)? != 0 {
                return Err(
                    "An ability that a kit consumes acts on who uses the item: its Target is 0.",
                );
            }
            if has(held.structure, "Activation")
                && whole(held.structure, &row.value, "Activation", wrong)? != 0
            {
                return Err(
                    "An ability that a kit consumes is started by the item: its Activation is 0.",
                );
            }
        }
    }
    Ok(())
}

/// How many state numbers the item of this name has.
fn state_numbers(items: Option<&Rows<'_>>, name: &str) -> Result<usize, &'static str> {
    let wrong = "State is a list of whole numbers.";
    let Some(held) = items else {
        return Ok(0);
    };
    let Some(row) = held.rows.iter().find(|row| *row.name == *name) else {
        return Ok(0);
    };
    match said(held.structure, &row.value, "State")? {
        Literal::List { items, .. } => Ok(items.len()),
        _ => Err(wrong),
    }
}

/// The tags that carry the state numbers of the item into its effect: the first
/// tag carries number 0, the next number 1, and so on.
fn state_tags(
    held: &Tables<'_>,
    item: &str,
    carried: &str,
    power: &str,
) -> Result<Vec<String>, &'static str> {
    if carried.trim().is_empty() {
        return Ok(Vec::new());
    }
    if power.is_empty() {
        return Err("A kit with StateTags needs the Effect that reads them.");
    }
    let mut named: Vec<&str> = Vec::new();
    for name in carried.split(',').map(str::trim) {
        if name.is_empty() {
            return Err(
                "StateTags names one tag for each state number, in order, with none left out.",
            );
        }
        if named.contains(&name) {
            return Err("StateTags names a tag once: each carries one state number.");
        }
        named.push(name);
    }
    if named.len() > state_numbers(held.items.as_ref(), item)? {
        return Err("A kit has more StateTags than its item has State numbers.");
    }
    Ok(named.into_iter().map(tag).collect())
}

/// What using the item does, as written in the kit.
fn consume(held: &Tables<'_>, drunk: &str, cast: &str) -> Result<String, &'static str> {
    if !drunk.is_empty() && !cast.is_empty() {
        return Err(
            "A kit consumes by Consume (an effect) or by ConsumeAbility (an ability), not both.",
        );
    }
    on_its_user(held.abilities.as_ref(), cast)?;
    let how = if !drunk.is_empty() {
        ["Effect(", &effect(drunk), ")"].concat()
    } else if !cast.is_empty() {
        ["Ability(", &ability(cast), ")"].concat()
    } else {
        return Ok(String::from("None"));
    };
    Ok(["Some(inventory_core::equipment::Consume::", &how, ")"].concat())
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
    let Some(kits) = held.kits.as_ref().filter(|kits| !kits.rows.is_empty()) else {
        return Ok(String::from(
            "    let kits = inventory_core::equipment::Kits::new();\n",
        ));
    };
    let mut out = String::from("    let mut kits = inventory_core::equipment::Kits::new();\n");
    let mut taken = Vec::new();
    for at in 0..kits.rows.len() {
        let item = field(kits, at, "Item")?;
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
        let cast = optional(kits, at, "ConsumeAbility")?;
        let carried = optional(kits, at, "StateTags")?;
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
        let used = consume(held, drunk, cast)?;
        let carried = state_tags(held, item, carried, power)?;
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
                ",\n            state_tags: ",
                &list(&carried),
                ",\n            consume: ",
                &used,
                ",\n        },\n    );\n",
            ]
            .concat(),
        );
    }
    Ok(out)
}
