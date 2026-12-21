//! The node that holds one entity's items and what it wears.
//!
//! Every function is one call of `inventory_core` on this node's inventory,
//! by the names the game declared. Items are named by their place in the bag
//! (`item_index_at`), which a graph can store and give back.

use crate::content::{Content, content, current, fail, whole};
use gas_godot::{AbilitySystemComponent, find_for_node, with_world};
use godot::classes::{INode, Node};
use godot::prelude::*;
use inventory_core::equipment::Equipment;
use inventory_core::{Inventory, ItemId, Need, Placement};
use std::rc::Rc;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct ItemBag {
    base: Base<Node>,
    pub(crate) inventory: Option<Inventory>,
    pub(crate) gear: Option<Equipment>,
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

    pub(crate) fn changed(&mut self) {
        self.signals().items_changed().emit();
    }

    /// Runs `work` on the bag, and tells listeners when it answered yes.
    fn edit(&mut self, work: impl FnOnce(&mut Inventory, &Content) -> bool) -> bool {
        let (Some(inventory), Some(content)) = (self.inventory.as_mut(), current(&self.content))
        else {
            fail(&["RPG: the bag is not ready, or no content is installed."]);
            return false;
        };
        let done = work(inventory, &content);
        if done {
            self.changed();
        }
        done
    }

    /// Runs `work` on the bag, the world and the equipment of this entity.
    pub(crate) fn wear(
        &mut self,
        work: impl FnOnce(&mut Equipment, &mut gas_core::world::World, &mut Inventory, &Content) -> bool,
    ) -> bool {
        let (Some(inventory), Some(gear), Some(content)) = (
            self.inventory.as_mut(),
            self.gear.as_mut(),
            current(&self.content),
        ) else {
            fail(&["RPG: the bag is not ready, or no content is installed."]);
            return false;
        };
        let done =
            with_world(|world| work(gear, world, inventory, &content)).is_ok_and(|done| done);
        if done {
            self.changed();
        }
        done
    }
}

#[godot_api(secondary)]
impl ItemBag {
    /// Puts units of an item in, wherever there is room.
    #[func]
    pub fn add_item(&mut self, name: StringName, count: i64) -> bool {
        self.edit(|bag, content| {
            let offer = content
                .item(&name.to_string())
                .zip(u32::try_from(count).ok());
            offer
                .and_then(|(proto, count)| bag.offer(proto, count))
                .is_some_and(|offer| bag.add_units(offer).is_ok())
        })
    }

    /// Puts one stack in at a cell of the grid.
    #[func]
    pub fn add_item_at(&mut self, name: StringName, count: i64, x: i64, y: i64) -> bool {
        self.edit(|bag, content| {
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
    #[func]
    pub fn take_items(&mut self, name: StringName, count: i64) -> bool {
        self.edit(|bag, content| {
            let need = content
                .item(&name.to_string())
                .zip(u32::try_from(count).ok());
            need.is_some_and(|(proto, count)| bag.exchange(&[Need { proto, count }], &[]).is_ok())
        })
    }

    /// Takes one whole item out.
    #[func]
    pub fn remove_item(&mut self, index: i64) -> bool {
        let id = self.id_of(index);
        self.edit(|bag, _| id.is_some_and(|id| bag.remove(id).is_ok()))
    }

    /// Takes `count` units out of one stack.
    #[func]
    pub fn take_from(&mut self, index: i64, count: i64) -> bool {
        let id = self.id_of(index);
        self.edit(|bag, _| {
            id.zip(u32::try_from(count).ok())
                .is_some_and(|(id, count)| bag.take(id, count).is_ok())
        })
    }

    /// Gives `take` and receives `give` in one step: all or nothing.
    #[func]
    pub fn exchange(
        &mut self,
        take: StringName,
        take_count: i64,
        give: StringName,
        give_count: i64,
    ) -> bool {
        self.edit(|bag, content| {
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

    #[func]
    pub fn move_item(&mut self, index: i64, x: i64, y: i64) -> bool {
        let id = self.id_of(index);
        self.edit(|bag, _| {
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

    #[func]
    pub fn rotate_item(&mut self, index: i64) -> bool {
        let id = self.id_of(index);
        self.edit(|bag, _| id.is_some_and(|id| bag.rotate(id).is_ok()))
    }

    /// Splits `count` units off a stack; the index of the new item, or -1.
    #[func]
    pub fn split_item(&mut self, index: i64, count: i64) -> i64 {
        let id = self.id_of(index);
        let mut made = -1;
        self.edit(|bag, _| {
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

    #[func]
    pub fn merge_items(&mut self, from: i64, into: i64) -> bool {
        let (a, b) = (self.id_of(from), self.id_of(into));
        self.edit(|bag, _| a.zip(b).is_some_and(|(a, b)| bag.merge(a, b).is_ok()))
    }

    #[func]
    pub fn sort_items(&mut self) -> bool {
        self.edit(|bag, _| bag.sort().is_ok())
    }

    #[func]
    pub fn set_item_state(&mut self, index: i64, slot: i64, value: i64) -> bool {
        let id = self.id_of(index);
        self.edit(|bag, _| {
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
    #[func]
    pub fn transfer_item(&mut self, index: i64, mut other: Gd<ItemBag>) -> bool {
        let id = self.id_of(index);
        let mut done = false;
        self.edit(|bag, _| {
            let mut there = other.bind_mut();
            done = match (id, there.inventory.as_mut()) {
                (Some(id), Some(target)) => bag.transfer(id, target).is_ok(),
                _ => false,
            };
            done
        });
        if done {
            other.bind_mut().changed();
        }
        done
    }

    #[func]
    pub fn count_of(&self, name: StringName) -> i64 {
        let (Some(content), Some(bag)) = (current(&self.content), self.inventory.as_ref()) else {
            return 0;
        };
        content
            .item(&name.to_string())
            .map_or(0, |proto| i64::from(bag.count_of(proto)))
    }

    #[func]
    pub fn has_item(&self, name: StringName) -> bool {
        self.count_of(name) > 0
    }

    /// How many items (stacks) the bag holds.
    #[func]
    pub fn item_total(&self) -> i64 {
        self.inventory.as_ref().map_or(0, |bag| whole(bag.len()))
    }

    /// The place in the bag of the `n`th item, or -1.
    #[func]
    pub fn item_index_at(&self, n: i64) -> i64 {
        let Ok(n) = usize::try_from(n) else {
            return -1;
        };
        let found = self.inventory.as_ref().and_then(|bag| bag.iter().nth(n));
        found.map_or(-1, |(id, _)| whole(id.index()))
    }

    /// The place in the bag of the first item made from `name`, or -1.
    #[func]
    pub fn find_item(&self, name: StringName) -> i64 {
        let (Some(content), Some(bag)) = (current(&self.content), self.inventory.as_ref()) else {
            return -1;
        };
        let Some(proto) = content.item(&name.to_string()) else {
            return -1;
        };
        let found = bag.iter().find(|(_, item)| item.proto == proto);
        found.map_or(-1, |(id, _)| whole(id.index()))
    }

    #[func]
    pub fn item_name(&self, index: i64) -> StringName {
        let held = self
            .id_of(index)
            .and_then(|id| self.inventory.as_ref()?.get(id));
        match (held, current(&self.content)) {
            (Some(item), Some(content)) => StringName::from(content.item_name(item.proto)),
            _ => StringName::default(),
        }
    }

    #[func]
    pub fn item_units(&self, index: i64) -> i64 {
        let held = self
            .id_of(index)
            .and_then(|id| self.inventory.as_ref()?.get(id));
        held.map_or(0, |item| i64::from(item.count))
    }

    /// Weight carried, in the units the game gave its items.
    #[func]
    pub fn carried_mass(&self) -> f64 {
        self.inventory
            .as_ref()
            .map_or(0.0, |bag| f64::from(bag.mass().0) / 1000.0)
    }

    #[func]
    pub fn occupied_cells(&self) -> i64 {
        self.inventory
            .as_ref()
            .map_or(0, |bag| i64::from(bag.occupied_cells()))
    }

    /// Counts every change; a screen redraws when it moves.
    #[func]
    pub fn revision(&self) -> i64 {
        self.inventory
            .as_ref()
            .map_or(0, |bag| whole(bag.revision()))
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
        self.gear = entity.map(Equipment::new);
        self.content = Some(content);
        if self.inventory.is_none() || self.gear.is_none() {
            fail(&["RPG: the bag found no valid rules, or no AbilitySystemComponent to stand on."]);
        }
    }
}
