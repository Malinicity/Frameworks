//! Handing in a finished quest, and what the journal refuses while it pays.

use super::{ORIGIN, QuestJournal};
use crate::bag::ItemBag;
use crate::content::{current, fail, whole};
use gas_godot::with_world;
use godot::prelude::*;
use quest_core::{QuestLog, QuestState};
use std::cell::RefCell;

impl QuestJournal {
    /// Whether a reward is being paid: the log is shared for as long as that
    /// lasts, so that it is read as it was committed. Says so, for what is refused.
    pub(super) fn at_work(log: &RefCell<QuestLog>) -> bool {
        let busy = log.try_borrow_mut().is_err();
        if busy {
            fail(&["RPG: the journal is already at work."]);
        }
        busy
    }
}

#[godot_api(secondary)]
impl QuestJournal {
    /// Hands in a finished quest: the reward is paid in one step, or nothing
    /// changes. Whoever hears the actor during the payment reads the quest and the
    /// bag as they were; their own signals follow once both are committed. A quest
    /// that neither asks for items nor pays in them is handed in with no bag.
    #[func(gd_self)]
    pub fn turn_in_quest(mut this: Gd<Self>, name: StringName) -> bool {
        // Gathered with the node borrowed, which is over before anything is told.
        let (content, log, owner) = {
            let mut held = this.bind_mut();
            let (Some(content), Some(owner)) = (current(&held.content), held.owner) else {
                fail(&["RPG: the journal needs its entity to pay a reward."]);
                return false;
            };
            let Some(log) = held.log.clone() else {
                return false;
            };
            if Self::at_work(&log) {
                return false;
            }
            held.read_items_if_dirty();
            (content, log, owner)
        };
        let Some(id) = content.quest(&name.to_string()) else {
            return false;
        };
        let reward = {
            let held = log.borrow();
            if held.state(id) != Some(QuestState::Active) || !held.ready(id) {
                return false;
            }
            content.book.get(id).and_then(|quest| quest.reward)
        };
        // The bag takes part only when the quest has to do with items.
        let needed = content
            .rewards
            .needs_inventory(&content.book, &content.item_levels, id);
        let mut lent = if needed {
            let Some(mut bag) = this.bind().bag_node() else {
                fail(&[
                    "RPG: the quest asks for items or pays in them and the journal has no bag.",
                ]);
                return false;
            };
            let Some((inventory, _)) = ItemBag::lend(&mut bag) else {
                return false;
            };
            Some((bag, inventory))
        } else {
            None
        };
        // How many events of a paid reward were lost; nothing when it was refused.
        let paid = {
            // The world's own listener finds the log busy and drops what it hears
            // of the payment.
            let _paying = log.borrow();
            match reward {
                None => Some(0),
                Some(reward) => {
                    let paying = with_world(|world| {
                        let rewards = &content.rewards;
                        let items = lent.as_mut().map(|(_, inventory)| inventory);
                        rewards.pay(reward, ORIGIN, world, owner, items)
                    });
                    match paying {
                        Ok(Ok(paid)) => Some(paid.events_lost),
                        _ => None,
                    }
                }
            }
        };
        // Committed together before anyone is told, so nothing heard pays it again.
        let done = paid.is_some() && log.borrow_mut().turn_in(id, |_| Ok::<(), ()>(())).is_ok();
        let mut bag = lent.map(|(mut bag, inventory)| {
            ItemBag::give_back(&mut bag, inventory);
            bag
        });
        if this.is_instance_valid() {
            let mut held = this.bind_mut();
            if done {
                // What was paid is read before anyone is told of the payment.
                held.resync();
            }
            held.announce();
        }
        if done {
            if let Some(bag) = bag.as_mut() {
                ItemBag::tell_changed(bag);
            }
            if let Some(lost) = paid.filter(|lost| *lost > 0)
                && this.is_instance_valid()
            {
                // Held while it tells, as the journal's other signals are.
                let mut held = this.bind_mut();
                held.signals().reward_events_lost().emit(&name, whole(lost));
            }
        }
        done
    }
}
