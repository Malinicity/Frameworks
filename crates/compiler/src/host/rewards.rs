//! What a quest pays.

use super::{Tables, ability, effect, field, list, number, one, tag, variable};
use crate::dialogue::words::upper;
use crate::emit::quoted;
use crate::rows::Rows;

/// The amount a row says in the field `name`.
fn amount(rows: &Rows<'_>, at: usize, name: &str) -> Result<u32, &'static str> {
    u32::try_from(number(rows, at, name)?)
        .ok()
        .filter(|amount| *amount > 0)
        .ok_or("An amount of a reward is a whole number from 1.")
}

fn need(item: &str, count: u32) -> String {
    [
        "inventory_core::Need { proto: ",
        &upper(item),
        ", count: ",
        &count.to_string(),
        " }",
    ]
    .concat()
}

fn offer(item: &str, count: u32) -> String {
    ["stock.offer(", &upper(item), ", ", &count.to_string(), ")?"].concat()
}

/// One row of `RewardItem`: a kind of item a reward takes or gives besides its columns.
struct Extra<'a> {
    reward: &'a str,
    gives: bool,
    item: &'a str,
    count: u32,
}

fn extras<'a>(held: &'a Tables<'_>) -> Result<Vec<Extra<'a>>, &'static str> {
    let Some(rows) = held.reward_items.as_ref() else {
        return Ok(Vec::new());
    };
    let row = |at| {
        let reward = field(rows, at, "Reward")?;
        if reward.is_empty() {
            return Err("A reward item needs the reward it belongs to.");
        }
        let item = field(rows, at, "Item")?;
        if item.is_empty() {
            return Err("A reward item needs the item it takes or gives.");
        }
        let gives = match field(rows, at, "Side")? {
            "Take" => false,
            "Give" => true,
            _ => return Err("The Side of a reward item is Take or Give."),
        };
        Ok(Extra {
            reward,
            gives,
            item,
            count: amount(rows, at, "Count")?,
        })
    };
    (0..rows.rows.len()).map(row).collect()
}

pub(super) fn rewards(held: &Tables<'_>) -> Result<String, &'static str> {
    let extras = extras(held)?;
    let Some(rewards) = held.rewards.as_ref().filter(|held| !held.rows.is_empty()) else {
        return Ok(String::from(
            "    let rewards = quest_core::reward::Rewards::new();\n",
        ));
    };
    let mut out = String::from("    let mut rewards = quest_core::reward::Rewards::new();\n");
    // Only what is given is offered from a stock, and the game denies an unused one.
    let gives = |at| field(rewards, at, "Give").is_ok_and(|give| !give.is_empty());
    if extras.iter().any(|extra| extra.gives) || (0..rewards.rows.len()).any(gives) {
        out.push_str(
            "    let stock = inventory_core::Inventory::new(std::rc::Rc::clone(&catalog), rules)?;\n",
        );
    }
    for (at, row) in rewards.rows.iter().enumerate() {
        let (take, give) = (field(rewards, at, "Take")?, field(rewards, at, "Give")?);
        let (power, spell) = (
            field(rewards, at, "Effect")?,
            field(rewards, at, "Ability")?,
        );
        let sent = field(rewards, at, "Event")?;
        let source = field(rewards, at, "Source")?;
        let source = if source.is_empty() {
            &*row.name
        } else {
            source
        };
        let (mut taken, mut given) = (Vec::new(), Vec::new());
        // One place says what a reward takes or gives of a kind of item: its column, or one
        // row of the table. A second one would leave it open whether the counts add up.
        let mut said = vec![(false, take), (true, give)];
        said.retain(|(_, item)| !item.is_empty());
        for extra in extras.iter().filter(|extra| *extra.reward == *row.name) {
            if said.contains(&(extra.gives, extra.item)) {
                return Err(
                    "A reward takes or gives a kind of item once: in its columns or in one row of RewardItem.",
                );
            }
            said.push((extra.gives, extra.item));
        }
        if !take.is_empty() {
            taken.push(need(take, amount(rewards, at, "TakeCount")?));
        }
        if !give.is_empty() {
            given.push(offer(give, amount(rewards, at, "GiveCount")?));
        }
        for extra in extras.iter().filter(|extra| *extra.reward == *row.name) {
            if extra.gives {
                given.push(offer(extra.item, extra.count));
            } else {
                taken.push(need(extra.item, extra.count));
            }
        }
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
