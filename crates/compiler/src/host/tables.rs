//! The tables of the game the cores take in, and how the bag is laid out.

use super::{SEVERAL, flag, listed, number, talks};
use crate::rows::{Rows, rows};
use crate::states::tied;
use std::cell::Cell;
use visual::semantic::Symbols;

pub(super) struct Tables<'a> {
    pub(super) items: Option<Rows<'a>>,
    pub(super) bag: Option<Rows<'a>>,
    pub(super) slots: Option<Rows<'a>>,
    pub(super) kits: Option<Rows<'a>>,
    pub(super) rewards: Option<Rows<'a>>,
    pub(super) events: Option<Rows<'a>>,
    pub(super) levels: Option<Rows<'a>>,
    pub(super) tags: Option<Rows<'a>>,
    pub(super) effects: Option<Rows<'a>>,
    pub(super) abilities: Option<Rows<'a>>,
    /// The first name of an absent table that the rows use.
    pub(super) undeclared: Cell<Option<&'static str>>,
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
        events: rows(symbols, "Event", SEVERAL)?,
        levels: rows(symbols, "Level", SEVERAL)?,
        tags: rows(symbols, "Tag", SEVERAL)?,
        effects: rows(symbols, "Effect", SEVERAL)?,
        abilities: rows(symbols, "Ability", SEVERAL)?,
        undeclared: Cell::new(None),
    }))
}

/// A game with no bag has no items: the smallest bag there is holds nothing.
const NO_BAG: &str = "    let rules = inventory_core::Rules {
        grid: None,
        capacity: None,
        max_items: 1,
    };
";

pub(super) fn rules(held: &Tables<'_>) -> Result<String, &'static str> {
    let Some(bag) = held.bag.as_ref() else {
        return Ok(String::from(NO_BAG));
    };
    let wide = u8::try_from(number(bag, 0, "Width")?);
    let high = u8::try_from(number(bag, 0, "Height")?);
    let (Ok(wide), Ok(high)) = (wide, high) else {
        return Err("The width and height of the bag are whole numbers from 1 to 64.");
    };
    if !(1..=64).contains(&wide) || !(1..=64).contains(&high) {
        return Err("The width and height of the bag are whole numbers from 1 to 64.");
    }
    let turn = flag(bag, 0, "MayTurn")?;
    let capacity = u32::try_from(number(bag, 0, "Capacity")?)
        .map_err(|_| "The capacity of the bag is zero (no limit) or a mass.")?;
    let most = u16::try_from(number(bag, 0, "MaxItems")?)
        .ok()
        .filter(|most| *most > 0)
        .ok_or("The bag holds at least one item.")?;
    let capacity = if capacity == 0 {
        String::from("None")
    } else {
        ["Some(inventory_core::Mass(", &capacity.to_string(), "))"].concat()
    };
    Ok([
        "    let rules = inventory_core::Rules {\n        grid: Some(inventory_core::Grid { width: ",
        &wide.to_string(),
        ", height: ",
        &high.to_string(),
        ", may_turn: ",
        &turn.to_string(),
        " }),\n        capacity: ",
        &capacity,
        ",\n        max_items: ",
        &most.to_string(),
        ",\n    };\n",
    ]
    .concat())
}

impl Tables<'_> {
    /// Where a name must be. Source may leave a name of an absent table to the code that
    /// uses it; a game cannot, so the first such name is kept for its build.
    pub(super) fn listed(
        &self,
        held: &Option<Rows<'_>>,
        name: &str,
        lacks: &'static str,
    ) -> Result<(), &'static str> {
        if held.is_some() {
            return listed(held, name, lacks);
        }
        if !name.is_empty() && self.undeclared.get().is_none() {
            self.undeclared.set(Some(lacks));
        }
        Ok(())
    }
}
