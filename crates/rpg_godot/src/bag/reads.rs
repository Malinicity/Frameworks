//! What a bag answers without changing: counts, names and weights.

use super::ItemBag;
use crate::content::{current, whole};
use godot::prelude::*;

#[godot_api(secondary)]
impl ItemBag {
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
