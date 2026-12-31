//! What an item bag does with equipment, and saving.

use crate::bag::ItemBag;
use crate::content::{current, fail, warn};
use gas_core::signals::EventData;
use gas_godot::AbilitySystemComponent;
use godot::prelude::*;
use inventory_core::{InventoryError, ItemProtoId, SlotSet};

impl ItemBag {
    /// What the slot of this name wears.
    fn worn_in(&self, slot: &StringName) -> Option<ItemProtoId> {
        let (gear, content) = (self.gear.as_ref()?, current(&self.content)?);
        let slot = content.slot(&slot.to_string())?;
        if self.lent {
            // While the equipment is at work: what was worn when it began.
            let mut worn = self.worn_then.iter();
            return worn.find(|(held, _)| *held == slot).map(|(_, item)| *item);
        }
        let gear = gear.try_borrow().ok()?;
        gear.worn_in(slot).map(|worn| worn.item.proto)
    }
}

#[godot_api(secondary)]
impl ItemBag {
    /// Wears an item in the slots named; the world may refuse for a tag, a place or a cost.
    #[func(gd_self)]
    pub fn equip_item(mut this: Gd<Self>, index: i64, slots: PackedStringArray) -> bool {
        let id = this.bind().id_of(index);
        Self::wear(&mut this, |gear, world, bag, content| {
            let mut set = SlotSet::default();
            for name in slots.as_slice() {
                let Some(slot) = content.slot(&name.to_string()) else {
                    return false;
                };
                set = set.union(SlotSet::of(&[slot]));
            }
            id.is_some_and(|id| gear.equip(world, bag, id, set, &content.kits).is_ok())
        })
    }

    #[func(gd_self)]
    pub fn unequip_slot(mut this: Gd<Self>, slot: StringName) -> bool {
        Self::wear(&mut this, |gear, world, bag, content| {
            content
                .slot(&slot.to_string())
                .is_some_and(|slot| gear.unequip(world, bag, slot).is_ok())
        })
    }

    #[func]
    pub fn is_slot_worn(&self, slot: StringName) -> bool {
        self.worn_in(&slot).is_some()
    }

    /// The name of the item a slot wears; empty when it wears none.
    #[func]
    pub fn worn_item_name(&self, slot: StringName) -> StringName {
        match (self.worn_in(&slot), current(&self.content)) {
            (Some(proto), Some(content)) => StringName::from(content.item_name(proto)),
            _ => StringName::default(),
        }
    }

    /// Uses up an item made to be used: its effects apply and a unit goes.
    #[func(gd_self)]
    pub fn consume_item(mut this: Gd<Self>, index: i64) -> bool {
        let id = this.bind().id_of(index);
        Self::wear(&mut this, |gear, world, bag, content| {
            id.is_some_and(|id| gear.consume(world, bag, id, &content.kits).is_ok())
        })
    }

    /// As `consume_item`, about another entity, such as a potion thrown at an enemy: the
    /// item's effect is applied to it, and its ability is activated as if it heard `event`
    /// about that target. False, with the item kept, when the world refuses.
    #[func(gd_self)]
    pub fn consume_item_about(
        mut this: Gd<Self>,
        index: i64,
        event: StringName,
        target: Gd<AbilitySystemComponent>,
    ) -> bool {
        let id = this.bind().id_of(index);
        let Some(about) = target.bind().entity() else {
            fail(&["RPG: the target component is not ready."]);
            return false;
        };
        let event = event.to_string();
        Self::wear(&mut this, |gear, world, bag, content| {
            let Some(tag) = world.table().find(&event) else {
                fail(&["RPG: \"", &event, "\" is not a tag of this game."]);
                return false;
            };
            let mut data = EventData::new(tag);
            data.target = Some(about);
            id.is_some_and(|id| {
                gear.consume_about(world, bag, id, &content.kits, data)
                    .is_ok()
            })
        })
    }

    /// The bag and what is worn, as one record.
    #[func]
    pub fn save_bytes(&self) -> PackedByteArray {
        // Half of a wear or of a payment is not a state to keep.
        if self.at_work() {
            return PackedByteArray::new();
        }
        let saved = match (self.gear.as_ref(), self.inventory.as_ref()) {
            (Some(gear), Some(bag)) => gear.try_borrow().ok().map(|gear| gear.save_bag(bag)),
            _ => None,
        };
        match saved {
            Some(Ok(bytes)) => PackedByteArray::from(bytes),
            Some(Err(InventoryError::Unnamed)) => {
                fail(&["RPG: the bag was not saved: an item or a slot has no name."]);
                PackedByteArray::new()
            }
            Some(Err(_)) => {
                fail(&["RPG: the bag was not saved: it cannot be written as a record."]);
                PackedByteArray::new()
            }
            None => PackedByteArray::new(),
        }
    }

    /// Replaces the bag and what is worn with a saved record; nothing changes if it is refused,
    /// and a warning says why. A record of the bag alone, from before what is worn was kept, is
    /// not taken.
    #[func(gd_self)]
    pub fn load_bytes(mut this: Gd<Self>, bytes: PackedByteArray) -> bool {
        let bytes = bytes.to_vec();
        Self::wear(&mut this, |gear, world, bag, content| {
            match gear.restore_bag(world, bag, &content.kits, &bytes) {
                Ok(()) => true,
                Err(refused) => {
                    warn(&[
                        "RPG: the saved bag was not loaded: ",
                        &refused.to_string(),
                        ".",
                    ]);
                    false
                }
            }
        })
    }
}
