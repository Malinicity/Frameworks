//! Which row of the `Bag` table a bag is: the one its node declares, and the one
//! it is changed to at run time, as when a backpack or a stash is enlarged.

use super::ItemBag;
use crate::content::{Content, current, fail};
use godot::prelude::*;
use inventory_core::{BagId, Inventory};
use std::rc::Rc;

/// The definition of this name, said when there is none. No name is the first one.
fn named(content: &Content, name: &StringName) -> Option<BagId> {
    let name = name.to_string();
    let found = if name.is_empty() {
        content.catalog.first_bag()
    } else {
        content.catalog.find_bag(&name)
    };
    if found.is_none() {
        fail(&["RPG: no bag is defined as ", &name]);
    }
    found
}

/// The empty inventory of a bag declared as `name`. A content that names no bags makes
/// every bag from its rules.
pub(super) fn made(content: &Content, name: &StringName) -> Option<Inventory> {
    let catalog = Rc::clone(&content.catalog);
    if name.is_empty() && catalog.first_bag().is_none() {
        return Inventory::new(catalog, content.rules);
    }
    Inventory::defined(catalog, named(content, name)?)
}

impl ItemBag {
    /// The name of the definition it has; before it is ready, the one declared.
    pub(super) fn definition_name(&self) -> StringName {
        let Some((inventory, content)) = self.inventory.as_ref().zip(current(&self.content)) else {
            return self.definition.clone();
        };
        let name = inventory
            .definition()
            .and_then(|id| content.catalog.bag_name(id));
        name.map_or_else(StringName::default, StringName::from)
    }

    /// The property was written: before the bag is ready it is declared, afterwards the
    /// bag is changed, and said when it cannot be.
    pub(super) fn declare_definition(&mut self, name: StringName) {
        if self.inventory.is_none() {
            self.definition = name;
            return;
        }
        let this = self.to_gd();
        // Whoever hears the bag change may ask it.
        let _released = self.base_mut();
        if !Self::set_definition(this.clone(), name.clone()) {
            fail(&["RPG: the bag cannot be changed to ", &name.to_string()]);
        }
    }
}

#[godot_api(secondary)]
impl ItemBag {
    /// Changes the bag to another row of the `Bag` table, by name; no name is the first
    /// row. What it holds stays, moved only where its cells are gone. False, and nothing
    /// changes, when it does not all fit.
    #[func(gd_self)]
    pub fn set_definition(mut this: Gd<Self>, name: StringName) -> bool {
        let mut answer = false;
        Self::edit(&mut this, |bag, content| {
            let Some(id) = named(content, &name) else {
                return false;
            };
            let before = bag.revision();
            answer = bag.redefine(id).is_ok();
            answer && bag.revision() != before
        });
        answer
    }
}
