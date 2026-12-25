//! What a quest pays.

use super::{Tables, ability, effect, field, known, list, names, number, one, tag, variable};
use crate::dialogue::words::upper;
use crate::emit::quoted;

pub(super) fn rewards(held: &Tables<'_>) -> Result<String, &'static str> {
    let item_names = names(&held.items);
    let Some(rewards) = held.rewards.as_ref().filter(|held| !held.rows.is_empty()) else {
        return Ok(String::from(
            "    let rewards = quest_core::reward::Rewards::new();\n",
        ));
    };
    let mut out = String::from("    let mut rewards = quest_core::reward::Rewards::new();\n");
    // Only what is given is offered from a stock, and the game denies an unused one.
    let gives = |at| field(rewards, at, "Give").is_ok_and(|give| !give.is_empty());
    if (0..rewards.rows.len()).any(gives) {
        out.push_str(
            "    let stock = inventory_core::Inventory::new(std::rc::Rc::clone(&catalog), rules)?;\n",
        );
    }
    for (at, row) in rewards.rows.iter().enumerate() {
        let (take, give) = (field(rewards, at, "Take")?, field(rewards, at, "Give")?);
        for name in [take, give] {
            known(
                &item_names,
                name,
                "A reward names an item that is not in the table of items.",
            )?;
        }
        let (power, spell) = (
            field(rewards, at, "Effect")?,
            field(rewards, at, "Ability")?,
        );
        let sent = field(rewards, at, "Event")?;
        held.listed(
            &held.effects,
            power,
            "A reward names an effect that is not in the table of effects.",
        )?;
        held.listed(
            &held.abilities,
            spell,
            "A reward names an ability that is not in the table of abilities.",
        )?;
        held.listed(
            &held.tags,
            sent,
            "A reward names an event tag that is not in the table of tags.",
        )?;
        let source = field(rewards, at, "Source")?;
        let source = if source.is_empty() {
            &*row.name
        } else {
            source
        };
        let amount = |name: &str| {
            u32::try_from(number(rewards, at, name)?)
                .ok()
                .filter(|amount| *amount > 0)
                .ok_or("An amount of a reward is a whole number from 1.")
        };
        let taken = if take.is_empty() {
            Vec::new()
        } else {
            let need = [
                "inventory_core::Need { proto: ",
                &upper(take),
                ", count: ",
                &amount("TakeCount")?.to_string(),
                " }",
            ];
            Vec::from([need.concat()])
        };
        let given = if give.is_empty() {
            Vec::new()
        } else {
            let offer = [
                "stock.offer(",
                &upper(give),
                ", ",
                &amount("GiveCount")?.to_string(),
                ")?",
            ];
            Vec::from([offer.concat()])
        };
        let events = one(sent, |name| {
            ["gas_core::signals::EventData::new(", &tag(name), ")"].concat()
        });
        out.push_str(
            &[
                "    let ",
                &variable(&row.name),
                " = rewards.add(quest_core::reward::Reward {\n        take: ",
                &list(&taken),
                ",\n        give: ",
                &list(&given),
                ",\n        effects: ",
                &list(&one(power, effect)),
                ",\n        tags: Vec::new(),\n        abilities: ",
                &list(&one(spell, ability)),
                ",\n        source: std::rc::Rc::from(",
                &quoted(source),
                "),\n        events: ",
                &list(&events),
                ",\n    })?;\n",
            ]
            .concat(),
        );
    }
    Ok(out)
}
