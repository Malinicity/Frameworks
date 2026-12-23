//! The node that holds one entity's items and what it wears.
//!
//! Every function is one call of `inventory_core` on this node's inventory,
//! by the names the game declared. Items are named by their place in the bag
//! (`item_index_at`), which a graph can store and give back.

use crate::content::{Content, content, current, fail, whole};
use gas_godot::{AbilitySystemComponent, find_for_node, with_world, with_world_or_later};
use godot::classes::notify::NodeNotification;
use godot::classes::{INode, Node};
use godot::prelude::*;
use inventory_core::equipment::Equipment;
use inventory_core::{Inventory, ItemId, Need, Placement};
use std::cell::RefCell;
use std::rc::Rc;

mod bundle;
mod reads;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct ItemBag {
    base: Base<Node>,
    pub(crate) inventory: Option<Inventory>,
    /// Shared only to be read by a save of the entity that wears it.
    pub(crate) gear: Option<Rc<RefCell<Equipment>>>,
    pub(crate) content: Option<Rc<Content>>,
}

#[godot_api]
impl ItemBag {
    /// Something in the bag changed: items came, went, moved or were worn.
    #[signal]
    pub fn items_changed();
}

impl ItemBag {
    fn entity_node(&self) -> Option<Gd<AbilitySystemComponent>> {
        find_for_node(&self.base().clone().upcast::<Node>())
    }

    pub(crate) fn id_of(&self, index: i64) -> Option<ItemId> {
        let wanted = usize::try_from(index).ok()?;
        let found = self
            .inventory
            .as_ref()?
            .iter()
            .find(|(id, _)| id.index() == wanted);
        found.map(|(id, _)| id)
    }

    /// Runs `work` on the bag with the borrow held, and tells listeners when it answered yes after
    /// the borrow is over: a listener may ask this bag again.
    fn edit(this: &mut Gd<Self>, work: impl FnOnce(&mut Inventory, &Content) -> bool) -> bool {
        let done = {
            let mut held = this.bind_mut();
            let content = current(&held.content);
            let (Some(inventory), Some(content)) = (held.inventory.as_mut(), content) else {
                fail(&["RPG: the bag is not ready, or no content is installed."]);
                return false;
            };
            work(inventory, &content)
        };
        if done {
            this.signals().items_changed().emit();
        }
        done
    }

    /// Runs `work` on the bag, the world and the equipment of this entity, and tells listeners
    /// afterwards, with no borrow held.
    pub(crate) fn wear(
        this: &mut Gd<Self>,
        work: impl FnOnce(&mut Equipment, &mut gas_core::world::World, &mut Inventory, &Content) -> bool,
    ) -> bool {
        let done = {
            let mut held = this.bind_mut();
            let held = &mut *held;
            let content = current(&held.content);
            let (Some(inventory), Some(gear), Some(content)) =
                (held.inventory.as_mut(), held.gear.as_ref(), content)
            else {
                fail(&["RPG: the bag is not ready, or no content is installed."]);
                return false;
            };
            let Ok(mut gear) = gear.try_borrow_mut() else {
                fail(&["RPG: the bag is already at work."]);
                return false;
            };
            with_world(|world| work(&mut gear, world, inventory, &content)).is_ok_and(|done| done)
        };
        if done {
            this.signals().items_changed().emit();
        }
        done
    }
}

#[godot_api(secondary)]
impl ItemBag {
    /// Puts units of an item in, wherever there is room.
    #[func(gd_self)]
    pub fn add_item(mut this: Gd<Self>, name: StringName, count: i64) -> bool {
        Self::edit(&mut this, |bag, content| {
            let offer = content
                .item(&name.to_string())
                .zip(u32::try_from(count).ok());
            offer
                .and_then(|(proto, count)| bag.offer(proto, count))
                .is_some_and(|offer| bag.add_units(offer).is_ok())
        })
    }

    /// Puts one stack in at a cell of the grid.
    #[func(gd_self)]
    pub fn add_item_at(mut this: Gd<Self>, name: StringName, count: i64, x: i64, y: i64) -> bool {
        Self::edit(&mut this, |bag, content| {
            let (Some(proto), Ok(count), Ok(x), Ok(y)) = (
                content.item(&name.to_string()),
                u32::try_from(count),
                u8::try_from(x),
                u8::try_from(y),
            ) else {
                return false;
            };
            let at = Placement {
                x,
                y,
                turned: false,
            };
            bag.offer(proto, count)
                .is_some_and(|offer| bag.add_at(offer, at).is_ok())
        })
    }

    /// Whether the units would fit.
    #[func]
    pub fn can_add_item(&mut self, name: StringName, count: i64) -> bool {
        let Some(content) = current(&self.content) else {
            return false;
        };
        let Some(bag) = self.inventory.as_mut() else {
            return false;
        };
        let offer = content
            .item(&name.to_string())
            .zip(u32::try_from(count).ok());
        offer
            .and_then(|(proto, count)| bag.offer(proto, count))
            .is_some_and(|offer| bag.space_for(&offer).is_ok_and(|room| room >= offer.count))
    }

    /// Takes units of an item out, from whichever stacks hold them.
    #[func(gd_self)]
    pub fn take_items(mut this: Gd<Self>, name: StringName, count: i64) -> bool {
        Self::edit(&mut this, |bag, content| {
            let need = content
                .item(&name.to_string())
                .zip(u32::try_from(count).ok());
            need.is_some_and(|(proto, count)| bag.exchange(&[Need { proto, count }], &[]).is_ok())
        })
    }

    /// Takes one whole item out.
    #[func(gd_self)]
    pub fn remove_item(mut this: Gd<Self>, index: i64) -> bool {
        let id = this.bind().id_of(index);
        Self::edit(&mut this, |bag, _| {
            id.is_some_and(|id| bag.remove(id).is_ok())
        })
    }

    /// Takes `count` units out of one stack.
    #[func(gd_self)]
    pub fn take_from(mut this: Gd<Self>, index: i64, count: i64) -> bool {
        let id = this.bind().id_of(index);
        Self::edit(&mut this, |bag, _| {
            id.zip(u32::try_from(count).ok())
                .is_some_and(|(id, count)| bag.take(id, count).is_ok())
        })
    }

    /// Gives `take` and receives `give` in one step: all or nothing.
    #[func(gd_self)]
    pub fn exchange(
        mut this: Gd<Self>,
        take: StringName,
        take_count: i64,
        give: StringName,
        give_count: i64,
    ) -> bool {
        Self::edit(&mut this, |bag, content| {
            let (Some(out), Some(inn)) = (
                content.item(&take.to_string()),
                content.item(&give.to_string()),
            ) else {
                return false;
            };
            let (Ok(out_count), Ok(in_count)) =
                (u32::try_from(take_count), u32::try_from(give_count))
            else {
                return false;
            };
            let Some(offer) = bag.offer(inn, in_count) else {
                return false;
            };
            bag.exchange(
                &[Need {
                    proto: out,
                    count: out_count,
                }],
                &[offer],
            )
            .is_ok()
        })
    }

    /// Whether `exchange` would go through, changing nothing.
    #[func]
    pub fn can_exchange(
        &mut self,
        take: StringName,
        take_count: i64,
        give: StringName,
        give_count: i64,
    ) -> bool {
        let (Some(content), Some(bag)) = (current(&self.content), self.inventory.as_ref()) else {
            return false;
        };
        let (Some(out), Some(inn)) = (
            content.item(&take.to_string()),
            content.item(&give.to_string()),
        ) else {
            return false;
        };
        let (Ok(out_count), Ok(in_count)) = (u32::try_from(take_count), u32::try_from(give_count))
        else {
            return false;
        };
        bag.offer(inn, in_count).is_some_and(|offer| {
            bag.can_exchange(
                &[Need {
                    proto: out,
                    count: out_count,
                }],
                &[offer],
            )
            .is_ok()
        })
    }

    #[func(gd_self)]
    pub fn move_item(mut this: Gd<Self>, index: i64, x: i64, y: i64) -> bool {
        let id = this.bind().id_of(index);
        Self::edit(&mut this, |bag, _| {
            let (Some(id), Ok(x), Ok(y)) = (id, u8::try_from(x), u8::try_from(y)) else {
                return false;
            };
            bag.move_to(
                id,
                Placement {
                    x,
                    y,
                    turned: false,
                },
            )
            .is_ok()
        })
    }

    #[func(gd_self)]
    pub fn rotate_item(mut this: Gd<Self>, index: i64) -> bool {
        let id = this.bind().id_of(index);
        Self::edit(&mut this, |bag, _| {
            id.is_some_and(|id| bag.rotate(id).is_ok())
        })
    }

    /// Splits `count` units off a stack; the index of the new item, or -1.
    #[func(gd_self)]
    pub fn split_item(mut this: Gd<Self>, index: i64, count: i64) -> i64 {
        let id = this.bind().id_of(index);
        let mut made = -1;
        Self::edit(&mut this, |bag, _| {
            let Some((id, count)) = id.zip(u32::try_from(count).ok()) else {
                return false;
            };
            bag.split(id, count).is_ok_and(|new| {
                made = whole(new.index());
                true
            })
        });
        made
    }

    #[func(gd_self)]
    pub fn merge_items(mut this: Gd<Self>, from: i64, into: i64) -> bool {
        let (a, b) = (this.bind().id_of(from), this.bind().id_of(into));
        Self::edit(&mut this, |bag, _| {
            a.zip(b).is_some_and(|(a, b)| bag.merge(a, b).is_ok())
        })
    }

    #[func(gd_self)]
    pub fn sort_items(mut this: Gd<Self>) -> bool {
        Self::edit(&mut this, |bag, _| bag.sort().is_ok())
    }

    #[func(gd_self)]
    pub fn set_item_state(mut this: Gd<Self>, index: i64, slot: i64, value: i64) -> bool {
        let id = this.bind().id_of(index);
        Self::edit(&mut this, |bag, _| {
            let Some((id, slot)) = id.zip(usize::try_from(slot).ok()) else {
                return false;
            };
            bag.set_state(id, slot, value).is_ok()
        })
    }

    #[func]
    pub fn item_state(&self, index: i64, slot: i64) -> i64 {
        let (Some(id), Ok(slot)) = (self.id_of(index), usize::try_from(slot)) else {
            return 0;
        };
        let held = self.inventory.as_ref().and_then(|bag| bag.get(id));
        let value = held.and_then(|item| item.state.get(slot).copied());
        value.map_or(0, i64::from)
    }

    /// Moves one item into another bag, all or nothing.
    #[func(gd_self)]
    pub fn transfer_item(mut this: Gd<Self>, index: i64, mut other: Gd<ItemBag>) -> bool {
        // The same bag twice would borrow itself twice: refused before the first borrow.
        if !other.is_instance_valid() || other.instance_id() == this.instance_id() {
            return false;
        }
        let done = {
            let mut here = this.bind_mut();
            let mut there = other.bind_mut();
            if current(&here.content).is_none() || current(&there.content).is_none() {
                fail(&["RPG: the bag is not ready, or no content is installed."]);
                return false;
            }
            let Some(id) = here.id_of(index) else {
                return false;
            };
            match (here.inventory.as_mut(), there.inventory.as_mut()) {
                (Some(from), Some(to)) => from.transfer(id, to).is_ok(),
                _ => false,
            }
        };
        if done {
            // Both borrows are over: a listener may read either bag again.
            other.signals().items_changed().emit();
            this.signals().items_changed().emit();
        }
        done
    }
}

#[godot_api]
impl INode for ItemBag {
    fn ready(&mut self) {
        let Some(content) = content() else {
            fail(&["RPG: install the content before a bag is ready."]);
            return;
        };
        self.inventory = Inventory::new(Rc::clone(&content.catalog), content.rules);
        let entity = self.entity_node().and_then(|node| node.bind().entity());
        self.gear = entity.map(|entity| Rc::new(RefCell::new(Equipment::new(entity))));
        if let (Some(node), Some(gear)) = (self.entity_node(), self.gear.as_ref()) {
            let gear = Rc::downgrade(gear);
            node.bind().brought_by(Box::new(move |world, into| {
                // A bag that is gone took back what it had brought.
                gear.upgrade().is_none_or(|gear| {
                    gear.try_borrow()
                        .map(|gear| gear.derived(world, into))
                        .is_ok()
                })
            }));
        }
        self.content = Some(content);
        if self.inventory.is_none() || self.gear.is_none() {
            fail(&["RPG: the bag found no valid rules, or no AbilitySystemComponent to stand on."]);
        }
    }

    fn on_notification(&mut self, what: NodeNotification) {
        if what != NodeNotification::PREDELETE {
            return;
        }
        // What the worn items brought leaves with the bag. The entity may outlive it, and the
        // world may be at work: then the removal waits for it.
        if let Some(gear) = self.gear.take() {
            with_world_or_later(move |world| {
                let taken = gear
                    .try_borrow_mut()
                    .is_ok_and(|mut gear| gear.detach(world).is_ok());
                if !taken {
                    fail(&["RPG: what a bag brought could not all be taken away."]);
                }
            });
        }
    }
}
