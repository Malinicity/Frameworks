//! What an item bag does with equipment, and saving.

use crate::bag::ItemBag;
use crate::content::current;
use godot::prelude::*;
use inventory_core::SlotSet;

#[godot_api(secondary)]
impl ItemBag {
    /// Wears an item in the slots named; the world may refuse for a tag, a place or a cost.
    #[func]
    pub fn equip_item(&mut self, index: i64, slots: PackedStringArray) -> bool {
        let id = self.id_of(index);
        self.wear(|gear, world, bag, content| {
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

    #[func]
    pub fn unequip_slot(&mut self, slot: StringName) -> bool {
        self.wear(|gear, world, bag, content| {
            content
                .slot(&slot.to_string())
                .is_some_and(|slot| gear.unequip(world, bag, slot).is_ok())
        })
    }

    #[func]
    pub fn is_slot_worn(&self, slot: StringName) -> bool {
        let (Some(gear), Some(content)) = (self.gear.as_ref(), current(&self.content)) else {
            return false;
        };
        content
            .slot(&slot.to_string())
            .is_some_and(|slot| gear.worn_in(slot).is_some())
    }

    /// Uses up an item made to be used: its effects apply and a unit goes.
    #[func]
    pub fn consume_item(&mut self, index: i64) -> bool {
        let id = self.id_of(index);
        self.wear(|gear, world, bag, content| {
            id.is_some_and(|id| gear.consume(world, bag, id, &content.kits).is_ok())
        })
    }

    /// The bag and what is worn, as one record.
    #[func]
    pub fn save_bytes(&self) -> PackedByteArray {
        let bytes = match (self.gear.as_ref(), self.inventory.as_ref()) {
            (Some(gear), Some(bag)) => gear.save_bag(bag).ok(),
            _ => None,
        };
        bytes.map_or_else(PackedByteArray::new, PackedByteArray::from)
    }

    /// Replaces the bag and what is worn with a saved record; nothing changes if it is refused.
    /// A record of the bag alone, from before what is worn was kept, is not taken.
    #[func]
    pub fn load_bytes(&mut self, bytes: PackedByteArray) -> bool {
        let bytes = bytes.to_vec();
        self.wear(|gear, world, bag, content| {
            gear.restore_bag(world, bag, &content.kits, &bytes).is_ok()
        })
    }
}
