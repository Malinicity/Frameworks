//! Several inventories changed as one: buying, selling, crafting, storing, picking up.

use crate::error::InventoryError;
use crate::ids::ItemId;
use crate::inventory::{Inventory, Need, Offer};
use std::rc::Rc;

/// Most inventories of one trade.
pub const MAX_TRADE_BAGS: usize = 8;
/// Most lines of one trade.
pub const MAX_TRADE_LINES: usize = 64;

/// One thing a trade does. Inventories are named by their place in the slice.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TradeLine {
    /// Units of a prototype, whatever their state, out of the first inventories that hold them.
    Take(Need),
    /// New units into one inventory.
    Give { into: usize, offer: Offer },
    /// Units of one stack, with its state: into another inventory, or out of the trade.
    Move {
        from: usize,
        item: ItemId,
        count: u32,
        into: Option<usize>,
    },
}

/// Why a trade was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TradeError {
    /// More inventories or lines than a trade holds.
    TooMany,
    /// A line names no inventory of the trade, or moves a stack into its own.
    NoSuchBag,
    /// The inventories are of different content.
    Foreign,
    /// An inventory refused.
    Items(InventoryError),
}

impl From<InventoryError> for TradeError {
    fn from(error: InventoryError) -> Self {
        Self::Items(error)
    }
}

fn one<B: AsMut<Inventory>>(bags: &mut [B], at: usize) -> Result<&mut Inventory, TradeError> {
    bags.get_mut(at)
        .map(AsMut::as_mut)
        .ok_or(TradeError::NoSuchBag)
}

/// Takes `need` out of the inventories in their order.
fn take<B: AsMut<Inventory>>(bags: &mut [B], need: Need) -> Result<(), TradeError> {
    if need.count == 0 {
        return Err(InventoryError::BadCount.into());
    }
    let mut left = need.count;
    for bag in bags {
        let bag = bag.as_mut();
        let count = bag.count_of(need.proto).min(left);
        if count > 0 {
            bag.take_units(Need { count, ..need })?;
            left -= count;
        }
    }
    if left > 0 {
        return Err(InventoryError::NotEnough.into());
    }
    Ok(())
}

/// Does every line: first the moved stacks leave, then what is taken is consumed, and
/// only then do the moved and the given go in, so the room the first two free counts.
///
/// The inventories are working copies: after a refusal they are partly changed and must be
/// dropped. Allocates nothing on inventories that were cloned with their room.
pub fn trade<B: AsMut<Inventory>>(bags: &mut [B], lines: &[TradeLine]) -> Result<(), TradeError> {
    if bags.len() > MAX_TRADE_BAGS || lines.len() > MAX_TRADE_LINES {
        return Err(TradeError::TooMany);
    }
    let mut content = None;
    for bag in &mut *bags {
        let catalog = bag.as_mut().catalog();
        match &content {
            None => content = Some(Rc::clone(catalog)),
            Some(first) if !Rc::ptr_eq(first, catalog) => return Err(TradeError::Foreign),
            Some(_) => {}
        }
    }
    let mut moving: [Option<(usize, Offer)>; MAX_TRADE_LINES] = [None; MAX_TRADE_LINES];
    for (line, held) in lines.iter().zip(&mut moving) {
        let TradeLine::Move {
            from,
            item,
            count,
            into,
        } = *line
        else {
            continue;
        };
        if into.is_some_and(|into| into == from || into >= bags.len()) {
            return Err(TradeError::NoSuchBag);
        }
        let bag = one(bags, from)?;
        let found = *bag.get(item).ok_or(InventoryError::NoSuchItem)?;
        bag.take(item, count)?;
        *held = into.map(|into| {
            let offer = Offer {
                proto: found.proto,
                count,
                state: found.state,
            };
            (into, offer)
        });
    }
    for line in lines {
        if let TradeLine::Take(need) = *line {
            take(bags, need)?;
        }
    }
    for (into, offer) in moving.into_iter().flatten() {
        one(bags, into)?.add_units(offer)?;
    }
    for line in lines {
        if let TradeLine::Give { into, offer } = *line {
            one(bags, into)?.add_units(offer)?;
        }
    }
    Ok(())
}

/// So that a slice of inventories is traded as it is.
impl AsMut<Inventory> for Inventory {
    fn as_mut(&mut self) -> &mut Self {
        self
    }
}
