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

#[godot_api(secondary)]
impl ItemBag {
    /// Cells across and down of the grid; zero for a bag without one.
    #[func]
    pub fn grid_size(&self) -> Vector2i {
        let grid = self.inventory.as_ref().and_then(|bag| bag.rules().grid);
        grid.map_or(Vector2i::ZERO, |grid| {
            Vector2i::new(i32::from(grid.width), i32::from(grid.height))
        })
    }

    /// The first cell the item covers, or (-1, -1) when it is on none.
    #[func]
    pub fn item_cell(&self, index: i64) -> Vector2i {
        let held = self
            .id_of(index)
            .and_then(|id| self.inventory.as_ref()?.get(id)?.at);
        held.map_or(Vector2i::new(-1, -1), |at| {
            Vector2i::new(i32::from(at.x), i32::from(at.y))
        })
    }

    /// The cells the item takes across and down, as it is turned.
    #[func]
    pub fn item_size(&self, index: i64) -> Vector2i {
        let held = self
            .id_of(index)
            .and_then(|id| self.inventory.as_ref()?.footprint(id));
        held.map_or(Vector2i::ZERO, |(wide, high)| {
            Vector2i::new(i32::from(wide), i32::from(high))
        })
    }

    #[func]
    pub fn item_turned(&self, index: i64) -> bool {
        let held = self
            .id_of(index)
            .and_then(|id| self.inventory.as_ref()?.get(id)?.at);
        held.is_some_and(|at| at.turned)
    }

    /// The path of the picture the item table gives the item, or nothing.
    #[func]
    pub fn item_icon(&self, index: i64) -> GString {
        let bag = self.inventory.as_ref();
        let held = self.id_of(index).and_then(|id| bag?.get(id));
        let path = held.and_then(|item| bag?.catalog().item_icon(item.proto));
        path.map_or_else(GString::new, GString::from)
    }
}
