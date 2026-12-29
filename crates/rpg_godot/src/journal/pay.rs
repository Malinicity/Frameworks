//! Handing in a finished quest, the bags lent for its reward and what the journal refuses
//! while it pays.

use super::{ORIGIN, QuestJournal};
use crate::bag::ItemBag;
use crate::content::{current, fail, whole};
use gas_godot::{Tell, with_world};
use godot::prelude::*;
use inventory_core::Inventory;
use quest_core::{QuestLog, QuestState};
use std::cell::RefCell;

/// The bags lent for one payment: the one that pays first, then those it may also take from.
#[derive(Default)]
struct Loan {
    nodes: Vec<Gd<ItemBag>>,
    held: Vec<Inventory>,
    /// What each revision was when it was lent: what moves is told.
    revisions: Vec<u64>,
}

impl Loan {
    /// Borrows all of them, or none: one that cannot be lent gives the others back.
    fn of(bags: impl Iterator<Item = Gd<ItemBag>>) -> Option<Self> {
        let mut loan = Self::default();
        for mut bag in bags {
            let Some((inventory, _)) = ItemBag::lend(&mut bag) else {
                loan.give_back();
                return None;
            };
            loan.revisions.push(inventory.revision());
            loan.held.push(inventory);
            loan.nodes.push(bag);
        }
        Some(loan)
    }

    /// Commits what was left in each. The bags to tell: the first, and any other that changed.
    fn give_back(self) -> Vec<Gd<ItemBag>> {
        let lent = self.nodes.into_iter().zip(self.held).zip(self.revisions);
        lent.enumerate()
            .filter_map(|(at, ((mut bag, inventory), revision))| {
                let moved = at == 0 || inventory.revision() != revision;
                ItemBag::give_back(&mut bag, inventory);
                moved.then_some(bag)
            })
            .collect()
    }
}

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
    /// changes. What it asks comes out of `bag` first, then of the extra bags.
    /// Whoever hears the actor during the payment reads the quest and the bags
    /// as they were; their own signals follow once all are committed. A quest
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
        // The bags take part only when the quest has to do with items, and the extra ones only
        // when something is asked of them.
        let needed = content
            .rewards
            .needs_inventory(&content.book, &content.item_levels, id);
        let mut loan = if needed {
            let held = this.bind();
            let Some(bag) = held.bag_node() else {
                fail(&[
                    "RPG: the quest asks for items or pays in them and the journal has no bag.",
                ]);
                return false;
            };
            let asks = reward
                .and_then(|reward| content.rewards.get(reward))
                .is_some_and(|reward| !reward.take.is_empty());
            let paying = Some(bag.instance_id());
            let extras: Vec<_> = if asks {
                held.extra_nodes(paying).collect()
            } else {
                Vec::new()
            };
            // Lending borrows each bag, never the journal.
            drop(held);
            let Some(loan) = Loan::of(std::iter::once(bag).chain(extras)) else {
                return false;
            };
            Some(loan)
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
                        let (items, others) = match loan.as_mut() {
                            Some(loan) => match loan.held.split_first_mut() {
                                Some((first, others)) => (Some(first), others),
                                None => (None, Default::default()),
                            },
                            None => (None, Default::default()),
                        };
                        rewards.pay_from(reward, ORIGIN, world, owner, items, others)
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
        let mut moved = loan.map_or_else(Vec::new, Loan::give_back);
        if this.is_instance_valid() {
            let mut held = this.bind_mut();
            if done {
                // What was paid is read before anyone is told of the payment.
                held.resync();
            }
            held.announce();
        }
        if done {
            moved.iter_mut().for_each(ItemBag::tell_changed);
            if let Some(lost) = paid.filter(|lost| *lost > 0)
                && this.is_instance_valid()
            {
                // Held while it tells, as the journal's other signals are.
                let mut held = this.bind_mut();
                let signal = held.signals_named.reward_events_lost.clone();
                held.tell(signal, |_| [name.to_variant(), whole(lost).to_variant()]);
            }
        }
        done
    }
}
