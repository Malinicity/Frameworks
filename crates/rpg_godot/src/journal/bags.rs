//! The bags the journal counts items in: the one it pays from and into, and the extra ones it
//! may also take from. All are followed by path, heard when they change and summed into the
//! levels that follow items.

use super::QuestJournal;
use crate::bag::ItemBag;
use crate::content::{Content, current, fail, warn};
use godot::prelude::*;
use godot::signal::ConnectHandle;
use quest_core::QuestLog;
use quest_core::gas::Bridge;
use std::cell::RefCell;
use std::rc::Rc;

/// An extra bag the paths name, and what hears it while the journal is in the tree.
pub(super) struct Extra {
    id: InstanceId,
    heard: Option<ConnectHandle>,
}

impl Extra {
    pub(super) fn disconnect(self) {
        if let Some(heard) = self.heard
            && heard.is_connected()
        {
            heard.disconnect();
        }
    }
}

/// The extra bags still alive.
fn alive(extras: &[Extra]) -> impl Iterator<Item = Gd<ItemBag>> + '_ {
    extras
        .iter()
        .filter_map(|extra| Gd::try_from_instance_id(extra.id).ok())
}

/// Reads how many of each item `bag` and the extra ones hold into the levels that follow
/// items; false, with nothing read, while one of them is not ready.
fn count(bag: &Gd<ItemBag>, extras: &[Extra], log: &mut QuestLog, content: &Content) -> bool {
    let ready = |bag: &Gd<ItemBag>| bag.bind().inventory.is_some();
    if !ready(bag) || !alive(extras).all(|extra| ready(&extra)) {
        return false;
    }
    Bridge::sync_item_counts(log, &content.item_levels, |proto| {
        let held = |bag: &Gd<ItemBag>| {
            let bag = bag.bind();
            bag.inventory
                .as_ref()
                .map_or(0, |held| held.count_of(proto))
        };
        alive(extras).fold(held(bag), |all, extra| all.saturating_add(held(&extra)))
    });
    true
}

/// Reads the items again into a log taken from a save. With no bag it is taken only when it
/// has nothing to do with items; a bag that is not ready cannot be read.
pub(super) fn restore_items(
    bag: Option<&Gd<ItemBag>>,
    extras: &[Extra],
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
    let read = count(bag, extras, loaded, content);
    if !read {
        warn(&["RPG: the saved journal was not loaded: a bag of the journal is not ready."]);
    }
    read
}

impl QuestJournal {
    fn bag_at(&self, path: &NodePath) -> Option<Gd<ItemBag>> {
        self.base()
            .get_node_or_null(path)?
            .try_cast::<ItemBag>()
            .ok()
    }

    /// The bag the path names now.
    pub(super) fn bag_node(&self) -> Option<Gd<ItemBag>> {
        self.bag_at(&self.bag)
    }

    /// The extra bags the paths name now, in their order, each bag once and never the one
    /// the journal pays with.
    pub(super) fn extra_nodes(
        &self,
        paying: Option<InstanceId>,
    ) -> impl Iterator<Item = Gd<ItemBag>> + '_ {
        let at = |at: usize| self.bag_at(&self.extra_bags.get(at)?);
        (0..self.extra_bags.len()).filter_map(move |index| {
            let bag = at(index)?;
            let id = Some(bag.instance_id());
            let again =
                id == paying || (0..index).any(|before| at(before).map(|b| b.instance_id()) == id);
            (!again).then_some(bag)
        })
    }

    /// Cuts the connections to the bags.
    pub(super) fn detach_bags(&mut self) {
        self.detach_bag();
        self.link.extras.drain(..).for_each(Extra::disconnect);
    }

    fn detach_bag(&mut self) {
        if let Some((_, bag)) = self.link.bag.take()
            && bag.is_connected()
        {
            bag.disconnect();
        }
    }

    /// Notes, when the bag says it changed, that its items are to be read. The bag may be
    /// changing while the journal is at work, so nothing else is done then.
    fn hear_bag(&self, bag: &Gd<ItemBag>) -> Option<ConnectHandle> {
        // A journal that is not ready yet has nothing to read into.
        let ready = self.log.is_some() && self.content.is_some();
        (ready && self.base().is_inside_tree()).then(|| {
            let dirty = Rc::clone(&self.link.items_dirty);
            bag.signals()
                .items_changed()
                .connect(move || dirty.set(true))
        })
    }

    /// The bag the path names now, with it and the extra ones listened to while in the tree.
    /// The node at a path may be replaced, a path moved or a bag come late: asked at every
    /// frame and before every use, it looks the paths up only after one of them or the tree
    /// changed.
    pub(super) fn follow_bags(&mut self) -> Option<Gd<ItemBag>> {
        if self.link.tree.is_none() && self.base().is_inside_tree() {
            let moved = Rc::clone(&self.link.moved);
            let tree = self.base().get_tree();
            let changed = tree.signals().tree_changed();
            self.link.tree = Some(changed.connect(move || moved.set(true)));
            self.link.moved.set(true);
        }
        let moved = self.link.moved.replace(false);
        let renamed = self.link.looked_extras != self.extra_bags;
        if self.link.tree.is_some() && !moved && !renamed && self.link.looked == self.bag {
            let held = self.link.bag.as_ref()?.0;
            return Gd::try_from_instance_id(held).ok();
        }
        self.link.looked = self.bag.clone();
        if renamed {
            // A copy: the array of the property may be changed in place.
            self.link.looked_extras = self.extra_bags.duplicate_shallow();
            self.refuse_what_is_no_bag();
        }
        let found = self.bag_node();
        let held = self.link.bag.as_ref().map(|(id, _)| *id);
        if held != found.as_ref().map(Gd::instance_id) {
            self.detach_bag();
            if let Some(bag) = found.as_ref()
                && let Some(heard) = self.hear_bag(bag)
            {
                self.link.bag = Some((bag.instance_id(), heard));
                self.link.items_dirty.set(true);
            }
        }
        self.follow_extras(found.as_ref().map(Gd::instance_id));
        found
    }

    fn follow_extras(&mut self, paying: Option<InstanceId>) {
        let heard = self.log.is_some() && self.content.is_some() && self.base().is_inside_tree();
        // Compared in place first: the tree changes often and the bags seldom.
        let mut held = self.link.extras.iter();
        let same = self.extra_nodes(paying).all(|bag| {
            held.next().is_some_and(|extra| {
                extra.id == bag.instance_id() && extra.heard.is_some() == heard
            })
        }) && held.next().is_none();
        if same {
            return;
        }
        let extras = self
            .extra_nodes(paying)
            .map(|bag| Extra {
                id: bag.instance_id(),
                heard: self.hear_bag(&bag),
            })
            .collect();
        std::mem::replace(&mut self.link.extras, extras)
            .into_iter()
            .for_each(Extra::disconnect);
        self.link.items_dirty.set(true);
    }

    /// A path that names a node which is no bag is a mistake of the scene. One that names
    /// nothing counts nothing until there is a bag there.
    fn refuse_what_is_no_bag(&self) {
        for path in self.extra_bags.iter_shared() {
            let node = self.base().get_node_or_null(&path);
            if node.is_some_and(|node| node.try_cast::<ItemBag>().is_err()) {
                fail(&[
                    "RPG: extra_bags names a node that is no ItemBag: ",
                    &path.to_string(),
                ]);
            }
        }
    }

    /// Reads the items left unread, before anything that looks at them; never scans a quiet bag.
    /// What could not be read stays to be read.
    pub(super) fn read_items_if_dirty(&mut self) {
        let bag = self.follow_bags();
        self.read_unread(bag);
    }

    /// The log with what the bags last told read into it, for a question that changes nothing.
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
            (Some(bag), Some(log), Some(content)) => log
                .try_borrow_mut()
                .is_ok_and(|mut log| count(&bag, &self.link.extras, &mut log, &content)),
            _ => false,
        };
        if !read {
            self.link.items_dirty.set(true);
        }
    }
}
