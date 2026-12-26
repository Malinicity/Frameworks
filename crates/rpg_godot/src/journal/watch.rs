//! What ties the journal to its owner: one listener while it is in the tree, the levels that
//! come from the world and cannot be written by hand, and the bag it reads items from.

use super::QuestJournal;
use crate::bag::ItemBag;
use crate::content::{Content, current, fail, warn};
use gas_core::world::ListenerId;
use gas_godot::{AbilitySystemComponent, find_for_node, with_world, with_world_or_later};
use godot::classes::Node;
use godot::prelude::*;
use godot::signal::ConnectHandle;
use quest_core::gas::{Bridge, QuestListener};
use quest_core::{LevelKey, QuestLog};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What the journal keeps of its link to the world.
#[derive(Default)]
pub(super) struct Link {
    /// Shared with the attachment, which waits when the world is at work.
    listener: Rc<Cell<Option<ListenerId>>>,
    /// Moves with every attach and detach: an attachment that waited and was overtaken does
    /// nothing.
    turn: Rc<Cell<u64>>,
    /// The bag told the journal its items changed, and the levels have not read them yet.
    /// Shared with the connection, which must not borrow the journal: the bag also changes while
    /// the journal itself is paying or loading.
    pub(super) items_dirty: Rc<Cell<bool>>,
    /// The bag connected to, by instance, and what cuts the connection: while the path names
    /// that node there is nothing to connect.
    bag: Option<(InstanceId, ConnectHandle)>,
    /// The path is looked up again only when it was changed or the tree was: nodes moved,
    /// renamed, added or removed, which the tree tells.
    looked: NodePath,
    moved: Rc<Cell<bool>>,
    tree: Option<ConnectHandle>,
}

/// Reads how many of each item the bag holds into the levels that follow items; false while the
/// bag is not ready or the log is busy.
fn read_items(bag: &Gd<ItemBag>, log: &RefCell<QuestLog>, content: &Content) -> bool {
    let at_bag = bag.bind();
    let (Some(inventory), Ok(mut log)) = (at_bag.inventory.as_ref(), log.try_borrow_mut()) else {
        return false;
    };
    Bridge::sync_items(&mut log, inventory, &content.item_levels);
    true
}

/// Reads the items again into a log taken from a save. With no bag it is taken only when it
/// has nothing to do with items; a bag that is not ready cannot be read.
pub(super) fn restore_items(
    bag: Option<&Gd<ItemBag>>,
    loaded: &mut QuestLog,
    content: &Content,
) -> bool {
    let Some(bag) = bag else {
        let stands = content
            .rewards
            .stands_without_inventory(loaded, &content.item_levels);
        if !stands {
            warn(&["RPG: the saved journal has to do with items and the journal has no bag."]);
        }
        return stands;
    };
    let at_bag = bag.bind();
    let Some(inventory) = at_bag.inventory.as_ref() else {
        return false;
    };
    Bridge::sync_items(loaded, inventory, &content.item_levels);
    true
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

    /// The entity the journal stands on, where it is now.
    pub(super) fn locate(&mut self) {
        let node = self.base().clone().upcast::<Node>();
        let component: Option<Gd<AbilitySystemComponent>> = find_for_node(&node);
        self.owner = component.and_then(|node| node.bind().entity());
        if self.owner.is_none() {
            fail(&["RPG: the journal found no AbilitySystemComponent to listen to."]);
        }
    }

    /// Starts hearing the owner: the levels are read from it, then its notices come to the log.
    /// One listener at a time. When the world is at work it starts when the work is done, after
    /// any removal asked before it.
    pub(super) fn attach(&mut self) {
        let (Some(owner), Some(log), Some(bridge)) =
            (self.owner, self.log.clone(), self.bridge.clone())
        else {
            return;
        };
        let turn = self.link.turn.get().wrapping_add(1);
        self.link.turn.set(turn);
        let (now, listener) = (Rc::clone(&self.link.turn), Rc::clone(&self.link.listener));
        with_world_or_later(move |world| {
            if now.get() != turn || listener.get().is_some() {
                return;
            }
            if let Ok(mut held) = log.try_borrow_mut() {
                bridge.sync(&mut held, world, owner);
            }
            let heard = Rc::new(QuestListener::new(Rc::clone(&log), bridge.clone()));
            listener.set(world.listen(owner, heard));
            if listener.get().is_none() {
                fail(&["RPG: the journal could not attach its listener."]);
            }
        });
    }

    /// Stops hearing the owner and the bag, now or as soon as the world is free.
    pub(super) fn detach(&mut self) {
        self.link.turn.set(self.link.turn.get().wrapping_add(1));
        self.detach_bag();
        if let Some(tree) = self.link.tree.take()
            && tree.is_connected()
        {
            tree.disconnect();
        }
        let (Some(owner), Some(id)) = (self.owner, self.link.listener.take()) else {
            return;
        };
        with_world_or_later(move |world| {
            world.unlisten(owner, id);
        });
    }

    /// The levels that follow the world, read from it: tags and attributes of the owner. False
    /// when the owner cannot be read.
    pub(super) fn read_world(
        bridge: &Bridge,
        log: &mut QuestLog,
        owner: gas_core::identity::EntityId,
    ) -> bool {
        with_world(|world| {
            let alive = world.contains(owner);
            if alive {
                bridge.sync(log, world, owner);
            }
            alive
        })
        .is_ok_and(|alive| alive)
    }

    /// Cuts the connection to the bag, if there is one.
    fn detach_bag(&mut self) {
        if let Some((_, bag)) = self.link.bag.take()
            && bag.is_connected()
        {
            bag.disconnect();
        }
    }

    /// The bag the path names now, listened to while in the tree. The node at a path may be
    /// replaced, the path moved or the bag come late: asked at every frame and before every
    /// use, it looks the path up only after the path or the tree changed.
    pub(super) fn follow_bag(&mut self) -> Option<Gd<ItemBag>> {
        if self.link.tree.is_none() && self.base().is_inside_tree() {
            let moved = Rc::clone(&self.link.moved);
            let tree = self.base().get_tree();
            let changed = tree.signals().tree_changed();
            self.link.tree = Some(changed.connect(move || moved.set(true)));
            self.link.moved.set(true);
        }
        let changed = self.link.moved.replace(false) || self.link.looked != self.bag;
        if self.link.tree.is_some() && !changed {
            let held = self.link.bag.as_ref()?.0;
            return Gd::try_from_instance_id(held).ok();
        }
        self.link.looked = self.bag.clone();
        let found = self.bag_node();
        let held = self.link.bag.as_ref().map(|(id, _)| *id);
        if held == found.as_ref().map(|bag| bag.instance_id()) {
            return found;
        }
        self.detach_bag();
        // A journal that is not ready yet has nothing to read into.
        let ready = self.log.is_some() && self.content.is_some();
        if let (true, Some(bag)) = (ready && self.base().is_inside_tree(), found.as_ref()) {
            // The bag may be changing while the journal is at work: the change is only noted,
            // and read by whoever looks next.
            let dirty = Rc::clone(&self.link.items_dirty);
            let connected = bag
                .signals()
                .items_changed()
                .connect(move || dirty.set(true));
            self.link.bag = Some((bag.instance_id(), connected));
            self.link.items_dirty.set(true);
        }
        found
    }

    /// Reads the items left unread, before anything that looks at them; never scans a quiet bag.
    /// What could not be read stays to be read.
    pub(super) fn read_items_if_dirty(&mut self) {
        let bag = self.follow_bag();
        self.read_unread(bag);
    }

    /// The log with what the bag last told read into it, for a question that changes nothing.
    pub(super) fn fresh_log(&self) -> Option<&Rc<RefCell<QuestLog>>> {
        let held = self.link.bag.as_ref();
        self.read_unread(held.and_then(|(id, _)| Gd::try_from_instance_id(*id).ok()));
        self.log.as_ref()
    }

    fn read_unread(&self, bag: Option<Gd<ItemBag>>) {
        if !self.link.items_dirty.replace(false) {
            return;
        }
        let read = match (bag, self.log.as_ref(), current(&self.content)) {
            (Some(bag), Some(log), Some(content)) => read_items(&bag, log, &content),
            _ => false,
        };
        if !read {
            self.link.items_dirty.set(true);
        }
    }

    /// Reads the owner and the bag into their levels again, as a payment leaves them: what the
    /// reward changed counts before anyone is told of the payment.
    pub(super) fn resync(&mut self) {
        let (Some(owner), Some(log), Some(bridge)) =
            (self.owner, self.log.clone(), self.bridge.clone())
        else {
            return;
        };
        self.link.items_dirty.set(true);
        self.read_items_if_dirty();
        Self::read_world(&bridge, &mut log.borrow_mut(), owner);
    }
}
