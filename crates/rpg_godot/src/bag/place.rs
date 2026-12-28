//! Where an item sits: moving it to a chosen cell, turned or not, of this bag or
//! of another.

use super::ItemBag;
use crate::content::{current, fail, whole};
use godot::prelude::*;
use inventory_core::{Inventory, ItemId, Placement};

/// A cell and a turn as the core takes them; `None` for a cell no grid has.
fn placement(x: i64, y: i64, turned: bool) -> Option<Placement> {
    let (Ok(x), Ok(y)) = (u8::try_from(x), u8::try_from(y)) else {
        return None;
    };
    Some(Placement { x, y, turned })
}

impl ItemBag {
    /// Runs `work` on this bag, the item `index` of it and another bag, and
    /// tells the listeners of both when it was done. Gives what `work` made.
    fn across<T>(
        this: &mut Gd<Self>,
        index: i64,
        mut other: Gd<ItemBag>,
        work: impl FnOnce(&mut Inventory, ItemId, &mut Inventory) -> Option<T>,
    ) -> Option<T> {
        // The same bag twice would borrow itself twice: refused before the first borrow.
        if !other.is_instance_valid() || other.instance_id() == this.instance_id() {
            return None;
        }
        let made = {
            let mut here = this.bind_mut();
            let mut there = other.bind_mut();
            if here.at_work() || there.at_work() {
                return None;
            }
            if current(&here.content).is_none() || current(&there.content).is_none() {
                fail(&["RPG: the bag is not ready, or no content is installed."]);
                return None;
            }
            let id = here.id_of(index)?;
            match (here.inventory.as_mut(), there.inventory.as_mut()) {
                (Some(from), Some(to)) => work(from, id, to),
                _ => None,
            }
        };
        if made.is_some() {
            // Both borrows are over: a listener may read either bag again.
            Self::tell_changed(&mut other);
            Self::tell_changed(this);
        }
        made
    }

    /// Moves one item to a place of another bag; its index there.
    pub(crate) fn hand_over(
        this: &mut Gd<Self>,
        index: i64,
        other: Gd<ItemBag>,
        at: Placement,
    ) -> Option<i64> {
        Self::across(this, index, other, |from, id, to| {
            let there = from.transfer_at(id, to, at).ok()?;
            Some(whole(there.index()))
        })
    }
}

#[godot_api(secondary)]
impl ItemBag {
    /// Moves one item to a cell of the grid, keeping how it is turned.
    #[func(gd_self)]
    pub fn move_item(this: Gd<Self>, index: i64, x: i64, y: i64) -> bool {
        let turned = this.bind().item_turned(index);
        Self::place_item(this, index, x, y, turned)
    }

    /// Moves one item to a cell of the grid, turned a quarter or not, in one step.
    #[func(gd_self)]
    pub fn place_item(mut this: Gd<Self>, index: i64, x: i64, y: i64, turned: bool) -> bool {
        let id = this.bind().id_of(index);
        Self::edit(&mut this, |bag, _| {
            id.zip(placement(x, y, turned))
                .is_some_and(|(id, at)| bag.move_to(id, at).is_ok())
        })
    }

    /// Moves one item into another bag, wherever there is room, all or nothing.
    #[func(gd_self)]
    pub fn transfer_item(mut this: Gd<Self>, index: i64, other: Gd<ItemBag>) -> bool {
        Self::across(&mut this, index, other, |from, id, to| {
            from.transfer(id, to).ok()
        })
        .is_some()
    }

    /// Moves one item to a cell of another bag, turned a quarter or not, all or nothing.
    #[func(gd_self)]
    pub fn transfer_item_at(
        mut this: Gd<Self>,
        index: i64,
        other: Gd<ItemBag>,
        x: i64,
        y: i64,
        turned: bool,
    ) -> bool {
        placement(x, y, turned)
            .is_some_and(|at| Self::hand_over(&mut this, index, other, at).is_some())
    }
}
