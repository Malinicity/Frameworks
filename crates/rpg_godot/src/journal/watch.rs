//! What ties the journal to its owner: one listener while it is in the tree, the levels that
//! come from the world and cannot be written by hand, and the bag it reads items from.

use super::QuestJournal;
use crate::content::{Content, fail};
use gas_core::world::ListenerId;
use gas_godot::{with_world, with_world_or_later};
use quest_core::LevelKey;
use quest_core::gas::{Bridge, QuestListener};
use std::cell::Cell;
use std::rc::Rc;

/// What the journal keeps of its link to the world.
#[derive(Default)]
pub(super) struct Link {
    pub(super) listener: Option<ListenerId>,
    /// The bag told the journal its items changed, and the levels have not read them yet.
    /// Shared with the connection, which must not borrow the journal: the bag also changes while
    /// the journal itself is paying or loading.
    pub(super) items_dirty: Rc<Cell<bool>>,
    pub(super) bag_wired: bool,
}

impl QuestJournal {
    /// Whether a level follows an item, a tag or an attribute, so that only the world sets it.
    pub(super) fn is_derived(content: &Content, key: LevelKey) -> bool {
        content.item_levels.iter().any(|(_, held)| *held == key)
            || content.tag_levels.iter().any(|(_, held)| *held == key)
            || content
                .attribute_levels
                .iter()
                .any(|(_, held)| *held == key)
    }

    /// Starts hearing the owner: the levels are read from it, then its notices come to the log.
    /// One listener at a time; nothing is published when the world refuses it.
    pub(super) fn attach(&mut self) -> bool {
        if self.link.listener.is_some() {
            return true;
        }
        let (Some(owner), Some(log), Some(bridge)) =
            (self.owner, self.log.clone(), self.bridge.clone())
        else {
            return false;
        };
        let attached = with_world(|world| {
            if !world.contains(owner) {
                return None;
            }
            bridge.sync(&mut log.borrow_mut(), world, owner);
            world.listen(
                owner,
                Rc::new(QuestListener::new(Rc::clone(&log), bridge.clone())),
            )
        });
        let Ok(Some(id)) = attached else {
            fail(&["RPG: the journal could not attach its listener."]);
            return false;
        };
        self.link.listener = Some(id);
        true
    }

    /// Stops hearing the owner now, or as soon as the world is free.
    pub(super) fn detach(&mut self) {
        let (Some(owner), Some(id)) = (self.owner, self.link.listener.take()) else {
            return;
        };
        with_world_or_later(move |world| {
            world.unlisten(owner, id);
        });
    }

    /// The levels that follow the world, read from it: tags and attributes of the owner.
    pub(super) fn read_world(
        bridge: &Bridge,
        log: &mut quest_core::QuestLog,
        owner: gas_core::identity::EntityId,
    ) -> bool {
        with_world(|world| bridge.sync(log, world, owner)).is_ok()
    }

    /// Listens once to the bag, so that the levels that follow items are read when it changes.
    pub(super) fn wire_bag(&mut self) {
        if self.link.bag_wired {
            return;
        }
        let Some(bag) = self.bag_node() else {
            return;
        };
        let dirty = Rc::clone(&self.link.items_dirty);
        bag.signals()
            .items_changed()
            .connect(move || dirty.set(true));
        self.link.bag_wired = true;
    }

    /// Reads the items into their levels when the bag changed since; never scans a quiet bag.
    pub(super) fn read_items_if_dirty(&mut self) {
        if self.link.items_dirty.take() {
            self.sync_items();
        }
    }
}

impl QuestJournal {
    /// Reads the owner and the bag into their levels again, as a payment leaves them: what the
    /// reward changed counts at once, and not at the next frame.
    pub(super) fn resync(&mut self) {
        let (Some(owner), Some(log), Some(bridge), Some(content)) = (
            self.owner,
            self.log.clone(),
            self.bridge.clone(),
            crate::content::current(&self.content),
        ) else {
            return;
        };
        if let Some(bag) = self.bag_node()
            && let Some(inventory) = bag.bind().inventory.as_ref()
        {
            Bridge::sync_items(&mut log.borrow_mut(), inventory, &content.item_levels);
        }
        Self::read_world(&bridge, &mut log.borrow_mut(), owner);
        self.link.items_dirty.set(false);
        self.announce();
    }
}
