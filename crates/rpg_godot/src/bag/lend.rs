//! The inventory lent out of its node while the world is at work with it.
//!
//! A wear or a payment tells signals before it is over, so the node is not
//! borrowed while it runs: the work is done on a copy of the inventory, which is
//! committed when it ends. Meanwhile the node answers with what was last
//! committed and refuses every write.

use super::ItemBag;
use crate::content::{Content, current, fail};
use gas_godot::{Tell, with_world};
use godot::prelude::*;
use inventory_core::equipment::Equipment;
use inventory_core::{Inventory, SlotSet};
use std::rc::Rc;

impl ItemBag {
    /// Whether the inventory is out; says so, for the write that is refused.
    pub(crate) fn at_work(&self) -> bool {
        let out = self.lent.is_some();
        if out {
            fail(&["RPG: the bag is already at work."]);
        }
        out
    }

    /// The slots that hold something now.
    fn worn_slots(&self, content: &Content) -> SlotSet {
        let held = self.gear.as_ref().and_then(|gear| gear.try_borrow().ok());
        let slots = content.slots.iter().map(|(_, slot)| *slot);
        slots
            .filter(|slot| {
                held.as_ref()
                    .is_some_and(|gear| gear.worn_in(*slot).is_some())
            })
            .fold(SlotSet::default(), |all, slot| {
                all.union(SlotSet::of(&[slot]))
            })
    }

    /// A copy of the inventory to work on, and the content. `None`, said, while
    /// it is out already or the bag is not ready.
    pub(crate) fn lend(this: &mut Gd<Self>) -> Option<(Inventory, Rc<Content>)> {
        let mut held = this.bind_mut();
        if held.at_work() {
            return None;
        }
        let content = current(&held.content).filter(|_| held.inventory.is_some());
        let Some(content) = content else {
            fail(&["RPG: the bag is not ready, or no content is installed."]);
            return None;
        };
        let worn = held.worn_slots(&content);
        let spare = held.spare.take();
        let inventory = held.inventory.as_ref()?;
        // Made with the bag; a new one only if a loan was never given back.
        let working = match spare {
            Some(mut spare) => {
                spare.clone_from(inventory);
                spare
            }
            None => inventory.clone(),
        };
        held.lent = Some(worn);
        Some((working, content))
    }

    /// Commits what the work left and takes writes again. The inventory that was
    /// committed becomes the room for the next loan. A bag that was freed
    /// meanwhile takes nothing.
    pub(crate) fn give_back(this: &mut Gd<Self>, inventory: Inventory) {
        if this.is_instance_valid() {
            let mut held = this.bind_mut();
            held.spare = held.inventory.replace(inventory);
            held.lent = None;
        }
    }

    /// Tells listeners the items changed. The node is held meanwhile, so the
    /// engine binding refuses a `free` from under the signal: the engine writes
    /// to the emitter after each listener. They may still ask and write,
    /// `queue_free` it, or free its body. A bag already freed tells nothing.
    pub(crate) fn tell_changed(this: &mut Gd<Self>) {
        if this.is_instance_valid() {
            let mut held = this.bind_mut();
            let name = held.signals_named.items_changed.clone();
            held.tell(name, |_| []);
        }
    }

    /// Runs `work` on the equipment of this entity, the world and the inventory,
    /// with the node free for whoever hears it, and tells listeners afterwards.
    pub(crate) fn wear(
        this: &mut Gd<Self>,
        work: impl FnOnce(&mut Equipment, &mut gas_core::world::World, &mut Inventory, &Content) -> bool,
    ) -> bool {
        let gear = this.bind().gear.clone();
        let Some(gear) = gear else {
            fail(&["RPG: the bag is not ready, or no content is installed."]);
            return false;
        };
        let Some((mut inventory, content)) = Self::lend(this) else {
            return false;
        };
        // The equipment is borrowed inside, so that a removal the world keeps for
        // later, as that of a bag freed meanwhile, finds it free.
        let done = with_world(|world| {
            gear.try_borrow_mut()
                .is_ok_and(|mut gear| work(&mut gear, world, &mut inventory, &content))
        })
        .is_ok_and(|done| done);
        Self::give_back(this, inventory);
        if done {
            Self::tell_changed(this);
        }
        done
    }
}
