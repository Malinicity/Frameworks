//! What ties the journal to its owner: one listener while it is in the tree and the levels that
//! come from the world and cannot be written by hand.

use super::QuestJournal;
use super::bags::Extra;
use crate::content::{Content, fail};
use gas_core::world::ListenerId;
use gas_godot::{AbilitySystemComponent, find_for_node, with_world, with_world_or_later};
use godot::classes::Node;
use godot::prelude::*;
use godot::signal::ConnectHandle;
use quest_core::gas::{Bridge, QuestListener};
use quest_core::{LevelKey, QuestLog};
use std::cell::Cell;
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
    pub(super) bag: Option<(InstanceId, ConnectHandle)>,
    /// The extra bags the paths name, in their order.
    pub(super) extras: Vec<Extra>,
    /// The paths are looked up again only when one was changed or the tree was: nodes moved,
    /// renamed, added or removed, which the tree tells.
    pub(super) looked: NodePath,
    pub(super) looked_extras: Array<NodePath>,
    pub(super) moved: Rc<Cell<bool>>,
    pub(super) tree: Option<ConnectHandle>,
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

    /// Stops hearing the owner and the bags, now or as soon as the world is free.
    pub(super) fn detach(&mut self) {
        self.link.turn.set(self.link.turn.get().wrapping_add(1));
        self.detach_bags();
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

    /// Reads the owner and the bags into their levels again, as a payment leaves them: what the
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
