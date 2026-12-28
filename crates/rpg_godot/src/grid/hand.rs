//! The item in hand: the one being dragged by the mouse or carried by the
//! keyboard or a gamepad. There is one for all the grids, as there is one
//! pointer. It stays in its bag until it is put down.

use super::ItemGrid;
use crate::ItemBag;
use crate::content::whole;
use gas_godot::Tell;
use godot::builtin::VarDictionary;
use godot::prelude::*;
use inventory_core::{Inventory, Item, ItemId, Placement};
use std::cell::Cell;

#[derive(Clone, Copy)]
pub(super) struct Hand {
    /// Tells this pick from any other.
    pub serial: i64,
    /// The grid it was picked from.
    pub grid: InstanceId,
    pub bag: InstanceId,
    /// The stack picked, and what it held then.
    pub id: ItemId,
    pub item: Item,
    /// Of its bag when it was picked. A loaded record brings its own, so the stack is
    /// compared too.
    pub revision: u64,
    /// Across and down as the item table says, not turned.
    pub size: (u8, u8),
    pub turned: bool,
    /// The cell of the item it was picked by, from its first one.
    pub grab: (u8, u8),
    /// By the mouse.
    pub dragged: bool,
}

impl Hand {
    /// The cells it takes across and down, as it is turned.
    pub(super) fn footprint(&self) -> (u8, u8) {
        if self.turned {
            (self.size.1, self.size.0)
        } else {
            self.size
        }
    }

    /// The first cell it takes when the cell it was picked by is on `cell`; none when that
    /// would be off the grid to the left or above.
    pub(super) fn origin(&self, (x, y): (u8, u8)) -> Option<Placement> {
        let (x, y) = (x.checked_sub(self.grab.0)?, y.checked_sub(self.grab.1)?);
        Some(Placement {
            x,
            y,
            turned: self.turned,
        })
    }

    /// A quarter turn about the cell it was picked by.
    pub(super) fn turn(&mut self) {
        self.turned = !self.turned;
        self.grab = (self.grab.1, self.grab.0);
    }

    /// The index of the stack picked, as the bag tells it.
    fn index(&self) -> i64 {
        whole(self.id.index())
    }

    /// Whether `inventory`, of the bag `of`, still holds the stack as it was picked.
    pub(super) fn stands_in(&self, of: InstanceId, inventory: &Inventory) -> bool {
        self.bag == of
            && inventory.revision() == self.revision
            && inventory.get(self.id) == Some(&self.item)
    }

    /// Its bag, while nothing there has changed since it was picked.
    fn source(&self) -> Option<Gd<ItemBag>> {
        let bag = Gd::<ItemBag>::try_from_instance_id(self.bag).ok()?;
        let held = bag.bind();
        let same = self.stands_in(self.bag, held.inventory.as_ref()?);
        drop(held);
        same.then_some(bag)
    }
}

thread_local! {
    static HAND: Cell<Option<Hand>> = const { Cell::new(None) };
    static PICKED: Cell<i64> = const { Cell::new(0) };
}

pub(super) fn held() -> Option<Hand> {
    HAND.get()
}

pub(super) fn hold(hand: Option<Hand>) {
    HAND.set(hand);
}

/// The item in hand, when `data` is that of its drag.
pub(super) fn carried(data: &Variant, key: &Variant) -> Option<Hand> {
    let data = data.try_to::<VarDictionary>().ok()?;
    let serial = data.get(key)?.try_to::<i64>().ok()?;
    held().filter(|held| held.dragged && held.serial == serial)
}

/// What putting the item down did.
enum Put {
    /// It is elsewhere now; its index there.
    Moved(i64),
    /// It was put where it was.
    Kept,
    Refused,
}

/// The other stack of the same kind under `cell`: what `moving` is merged into when it is
/// put there in its own bag.
fn onto(bag: &Inventory, moving: ItemId, cell: (u8, u8)) -> Option<ItemId> {
    let other = bag
        .item_at(cell.0, cell.1)
        .filter(|other| *other != moving)?;
    (bag.get(other)?.proto == bag.get(moving)?.proto).then_some(other)
}

/// Puts the item of `hand` with its grabbed cell on `cell` of the grid of `to`. On a stack of
/// the same kind of the same bag it is merged into it.
fn put_down(to: Gd<ItemBag>, hand: Hand, cell: (u8, u8)) -> Put {
    let Some(mut from) = hand.source() else {
        return Put::Refused;
    };
    let same = from.instance_id() == to.instance_id();
    if same {
        let held = to.bind();
        let into = held.inventory.as_ref();
        let into = into.and_then(|bag| onto(bag, hand.id, cell));
        drop(held);
        if let Some(into) = into.map(|into| whole(into.index())) {
            return if ItemBag::merge_items(to, hand.index(), into) {
                Put::Moved(into)
            } else {
                Put::Refused
            };
        }
    }
    let Some(at) = hand.origin(cell) else {
        return Put::Refused;
    };
    if !same {
        let moved = ItemBag::hand_over(&mut from, hand.index(), to, at);
        return moved.map_or(Put::Refused, Put::Moved);
    }
    if hand.item.at == Some(at) {
        return Put::Kept;
    }
    let (x, y) = (i64::from(at.x), i64::from(at.y));
    if ItemBag::place_item(to, hand.index(), x, y, at.turned) {
        Put::Moved(hand.index())
    } else {
        Put::Refused
    }
}

impl ItemGrid {
    /// The item that covers `cell`, to be taken in hand.
    fn pick(&self, cell: (u8, u8), dragged: bool) -> Option<Hand> {
        let bag = self.live_bag().filter(|_| self.editable)?;
        let grid = self.base().instance_id();
        let held = bag.bind();
        let inventory = held.inventory.as_ref()?;
        let id = inventory.item_at(cell.0, cell.1)?;
        let item = inventory.get(id)?;
        let at = item.at?;
        let serial = PICKED.get().wrapping_add(1);
        PICKED.set(serial);
        Some(Hand {
            serial,
            grid,
            bag: bag.instance_id(),
            id,
            item: *item,
            revision: inventory.revision(),
            size: inventory.catalog().get(item.proto)?.size,
            turned: at.turned,
            grab: (cell.0.checked_sub(at.x)?, cell.1.checked_sub(at.y)?),
            dragged,
        })
    }

    /// Picks up the item under the cursor, or puts down the one in hand. Whether there was
    /// anything to do.
    pub(super) fn toggle_hand(&mut self) -> bool {
        if held().is_some() {
            self.put();
            return true;
        }
        let Some(hand) = self.pick(self.cursor, false) else {
            return false;
        };
        hold(Some(hand));
        self.redraw_all();
        true
    }

    /// Takes the item under a drag that starts at `at`; what tells the pick apart.
    pub(super) fn dragged_from(&mut self, at: Vector2) -> Option<i64> {
        let cell = self.cell_at(at)?;
        let hand = self.pick(cell, true)?;
        hold(Some(hand));
        let preview = self.make_preview(&hand);
        self.base_mut().set_drag_preview(&preview);
        self.preview = Some(preview);
        self.redraw_all();
        Some(hand.serial)
    }

    pub(super) fn drag_ended(&mut self) {
        self.over.set(None);
        self.preview = None;
        if held().is_some_and(|held| held.dragged) {
            hold(None);
        }
        self.base_mut().queue_redraw();
    }

    /// Lets go of the item in hand, which stays where it was.
    pub(super) fn let_go(&mut self) {
        hold(None);
        self.redraw_all();
    }

    /// Puts the item in hand down at the cursor. A refused one stays in hand, unless the
    /// mouse had it: its drag is over.
    pub(super) fn put(&mut self) {
        let Some(hand) = held() else {
            return;
        };
        let to = self.live_bag().filter(|_| self.editable);
        let cell = self.cursor;
        let done = match to {
            // Whoever hears the bag change may ask this grid.
            Some(to) => {
                let _released = self.base_mut();
                put_down(to, hand, cell)
            }
            None => Put::Refused,
        };
        match done {
            Put::Moved(index) => {
                self.let_go();
                self.tell(self.keys.moved.clone(), |_| [index.to_variant()]);
                self.point(cell);
            }
            Put::Kept => self.let_go(),
            Put::Refused => {
                if hand.dragged {
                    self.let_go();
                }
                self.tell(self.keys.refused.clone(), |_| [hand.index().to_variant()]);
            }
        }
    }

    /// Whether the item in hand would be taken with its grabbed cell on `cell`. Weight and
    /// the number of stacks of the other bag are only asked when it is put down.
    pub(super) fn takes(&self, hand: &Hand, cell: (u8, u8)) -> bool {
        let (Some(to), Some(from)) = (self.live_bag().filter(|_| self.editable), hand.source())
        else {
            return false;
        };
        let held = to.bind();
        let Some(bag) = held.inventory.as_ref() else {
            return false;
        };
        let moving = (from.instance_id() == to.instance_id()).then_some(hand.id);
        if let Some(moving) = moving
            && let Some(into) = onto(bag, moving, cell)
        {
            return bag.can_merge(moving, into);
        }
        hand.origin(cell)
            .is_some_and(|at| bag.has_room_at(hand.item.proto, at, moving))
    }
}
