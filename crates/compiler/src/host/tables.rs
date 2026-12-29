//! The tables of the game the cores take in, and how each bag is laid out.

use super::{SEVERAL, flag, number, talks};
use crate::emit::quoted;
use crate::relations;
use crate::rows::{Rows, rows};
use crate::states::tied;
use visual::semantic::Symbols;
use visual::semantic::relations::Target;

pub(super) struct Tables<'a> {
    pub(super) items: Option<Rows<'a>>,
    pub(super) bag: Option<Rows<'a>>,
    pub(super) slots: Option<Rows<'a>>,
    pub(super) kits: Option<Rows<'a>>,
    pub(super) rewards: Option<Rows<'a>>,
    pub(super) reward_items: Option<Rows<'a>>,
    pub(super) events: Option<Rows<'a>>,
    pub(super) levels: Option<Rows<'a>>,
    pub(super) tags: Option<Rows<'a>>,
    pub(super) effects: Option<Rows<'a>>,
    pub(super) abilities: Option<Rows<'a>>,
    /// The first name of an absent table that the rows use.
    pub(super) undeclared: Option<&'static str>,
}

/// The table called `name`, when it has rows.
fn filled<'a>(symbols: &'a Symbols, name: &str) -> Result<Option<Rows<'a>>, &'static str> {
    Ok(rows(symbols, name, SEVERAL)?.filter(|held| !held.rows.is_empty()))
}

/// The tables, or `None` when the document has nothing the cores take in: no item, no
/// dialogue, no quest and no tree that reaches them. Items are held in a bag, so items
/// with no bag to hold them install nothing either.
pub(super) fn tables(symbols: &Symbols) -> Result<Option<Tables<'_>>, &'static str> {
    let (items, bag) = (filled(symbols, "Item")?, filled(symbols, "Bag")?);
    let taken = items.is_some()
        || filled(symbols, "Quest")?.is_some()
        || !talks(symbols).is_empty()
        || tied(symbols);
    if !taken || (items.is_some() && bag.is_none()) {
        return Ok(None);
    }
    Ok(Some(Tables {
        items,
        bag,
        slots: rows(symbols, "Slot", SEVERAL)?,
        kits: rows(symbols, "Kit", SEVERAL)?,
        rewards: rows(symbols, "Reward", SEVERAL)?,
        reward_items: rows(symbols, "RewardItem", SEVERAL)?,
        events: rows(symbols, "Event", SEVERAL)?,
        levels: rows(symbols, "Level", SEVERAL)?,
        tags: rows(symbols, "Tag", SEVERAL)?,
        effects: rows(symbols, "Effect", SEVERAL)?,
        abilities: rows(symbols, "Ability", SEVERAL)?,
        undeclared: None,
    }))
}

/// Every name the rows of the game's tables give is that of a row of its table; a name
/// of a table that code may declare is kept for the build. The rows of the quests are
/// admitted where the quests are written, which is also without a game.
pub(super) fn named<'a>(
    symbols: &'a Symbols,
    mut held: Tables<'a>,
) -> Result<Tables<'a>, &'static str> {
    let of = [
        "Kit",
        "Reward",
        "RewardItem",
        "Event",
        "Level",
        "Quest",
        "Objective",
        "Requirement",
        "Failure",
    ];
    for name in of {
        let Some(table) = rows(symbols, name, SEVERAL)? else {
            continue;
        };
        let missing = relations::admit(symbols, table.structure, table.rows, |link| {
            link.to != Target::Row("Quest")
        })?;
        held.undeclared = held.undeclared.or(missing);
    }
    Ok(held)
}

/// A game with no bag has no items: the smallest bag there is holds nothing.
const NO_BAG: &str = "    let rules = inventory_core::Rules {
        grid: None,
        capacity: None,
        max_items: 1,
    };
";

/// The fields of one row of `Bag`, as the three fields of its rules.
fn fields(bag: &Rows<'_>, at: usize) -> Result<[String; 3], &'static str> {
    let wide = u8::try_from(number(bag, at, "Width")?);
    let high = u8::try_from(number(bag, at, "Height")?);
    let (Ok(wide), Ok(high)) = (wide, high) else {
        return Err("The width and height of the bag are whole numbers from 1 to 64.");
    };
    if !(1..=64).contains(&wide) || !(1..=64).contains(&high) {
        return Err("The width and height of the bag are whole numbers from 1 to 64.");
    }
    let turn = flag(bag, at, "MayTurn")?;
    let capacity = u32::try_from(number(bag, at, "Capacity")?)
        .map_err(|_| "The capacity of the bag is zero (no limit) or a mass.")?;
    let most = u16::try_from(number(bag, at, "MaxItems")?)
        .ok()
        .filter(|most| *most > 0)
        .ok_or("The bag holds at least one item.")?;
    let capacity = if capacity == 0 {
        String::from("None")
    } else {
        ["Some(inventory_core::Mass(", &capacity.to_string(), "))"].concat()
    };
    let grid = [
        "Some(inventory_core::Grid { width: ",
        &wide.to_string(),
        ", height: ",
        &high.to_string(),
        ", may_turn: ",
        &turn.to_string(),
        " })",
    ]
    .concat();
    Ok([grid, capacity, most.to_string()])
}

/// The rules of the first row, which a bag has when nothing says which definition it is.
pub(super) fn rules(held: &Tables<'_>) -> Result<String, &'static str> {
    let Some(bag) = held.bag.as_ref() else {
        return Ok(String::from(NO_BAG));
    };
    // The items are signed with this text: it stays as it was for the records signed before.
    let [grid, capacity, most] = fields(bag, 0)?;
    Ok([
        "    let rules = inventory_core::Rules {\n        grid: ",
        &grid,
        ",\n        capacity: ",
        &capacity,
        ",\n        max_items: ",
        &most,
        ",\n    };\n",
    ]
    .concat())
}

/// Every row of `Bag` as a definition of the catalog, chained on it; outside what a save signs.
pub(super) fn bags(held: &Tables<'_>) -> Result<String, &'static str> {
    let Some(bag) = held.bag.as_ref() else {
        return Ok(String::new());
    };
    let mut rows = Vec::new();
    for (at, row) in bag.rows.iter().enumerate() {
        let made = if at == 0 {
            String::from("rules")
        } else {
            let [grid, capacity, most] = fields(bag, at)?;
            [
                "inventory_core::Rules { grid: ",
                &grid,
                ", capacity: ",
                &capacity,
                ", max_items: ",
                &most,
                " }",
            ]
            .concat()
        };
        rows.push(["(", &quoted(&row.name), ", ", &made, ")"].concat());
    }
    Ok([".with_bags(&[", &rows.join(", "), "]).ok()?"].concat())
}
