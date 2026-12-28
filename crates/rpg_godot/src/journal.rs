//! The node that keeps one entity's quests.
//!
//! Every function is one call of `quest_core` on this node's log, by the names
//! the game declared. What the entity's tags and attributes do reaches the log
//! through the bridge of `quest_core::gas`, as levels the game named.

use crate::content::{Content, content, current, fail, whole};
use gas_core::signals::Origin;
use gas_godot::freeing;
use gas_godot::with_world;
use godot::classes::notify::NodeNotification;
use godot::classes::{INode, Node};
use godot::prelude::*;
use quest_core::gas::Bridge;
use quest_core::{QuestId, QuestLog, QuestState};
use std::cell::RefCell;
use std::rc::Rc;
use watch::Link;

mod announce;
mod bags;
mod pay;
mod save;
mod texts;
mod watch;

/// The marker the quests put on the events their rewards raise.
const ORIGIN: Origin = Origin(0x5155);

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct QuestJournal {
    base: Base<Node>,
    /// The bag whose items the quests count and whose room the rewards use. Quests that
    /// neither ask for items nor pay in them need none.
    #[export]
    bag: NodePath,
    /// More bags whose items the quests count and a hand-in may take from, after `bag`: a
    /// stash, say. What rewards give still goes into `bag`, without which none is counted.
    #[export]
    extra_bags: Array<NodePath>,
    log: Option<Rc<RefCell<QuestLog>>>,
    content: Option<Rc<Content>>,
    bridge: Option<Bridge>,
    owner: Option<gas_core::identity::EntityId>,
    link: Link,
    said: announce::Said,
    signals_named: announce::Signals,
}

#[godot_api]
impl QuestJournal {
    /// A quest changed state: 0 locked, 1 available, 2 active, 3 completed, 4 failed, 5 abandoned.
    #[signal]
    pub fn quest_state_changed(quest: StringName, state: i64);
    #[signal]
    pub fn objective_progressed(quest: StringName, objective: i64, count: i64);
    #[signal]
    pub fn objective_completed(quest: StringName, objective: i64);
    /// Every required objective is done: the quest can be turned in.
    #[signal]
    pub fn quest_ready(quest: StringName);
    /// A reward was paid, but this many of its events could not be sent.
    #[signal]
    pub fn reward_events_lost(quest: StringName, count: i64);
}

fn number(state: QuestState) -> i64 {
    i64::from(state as u8)
}

/// How many times an event is counted; none for what counts nothing.
fn times(amount: i64) -> Option<i32> {
    i32::try_from(amount).ok().filter(|amount| *amount > 0)
}

/// The state a number stands for, as `number` gives it.
fn state_of(number_of: i64) -> Option<QuestState> {
    [
        QuestState::Locked,
        QuestState::Available,
        QuestState::Active,
        QuestState::Completed,
        QuestState::Failed,
        QuestState::Abandoned,
    ]
    .into_iter()
    .find(|state| number(*state) == number_of)
}

impl QuestJournal {
    /// Runs `work` on the log, then tells listeners what it did.
    fn edit<R>(&mut self, work: impl FnOnce(&mut QuestLog, &Content) -> R) -> Option<R> {
        let (Some(log), Some(content)) = (self.log.clone(), current(&self.content)) else {
            fail(&["RPG: the journal is not ready, or no content is installed."]);
            return None;
        };
        if Self::at_work(&log) {
            return None;
        }
        self.read_items_if_dirty();
        let result = work(&mut log.borrow_mut(), &content);
        self.announce();
        Some(result)
    }

    /// A dialogue or a game asks to take a quest by number.
    pub(crate) fn accept_id(&mut self, id: QuestId) -> bool {
        self.edit(|log, _| log.accept(id).is_ok())
            .is_some_and(|done| done)
    }

    /// False when the journal cannot take it now.
    pub(crate) fn hear_id(&mut self, key: quest_core::EventKey) -> bool {
        self.edit(|log, _| log.hear(key, 1)).is_some()
    }

    pub(crate) fn log(&self) -> Option<Rc<RefCell<QuestLog>>> {
        self.fresh_log().cloned()
    }
}

#[godot_api(secondary)]
impl QuestJournal {
    #[func]
    pub fn accept_quest(&mut self, name: StringName) -> bool {
        self.edit(|log, content| {
            content
                .quest(&name.to_string())
                .is_some_and(|id| log.accept(id).is_ok())
        })
        .is_some_and(|done| done)
    }

    #[func]
    pub fn abandon_quest(&mut self, name: StringName) -> bool {
        self.edit(|log, content| {
            content
                .quest(&name.to_string())
                .is_some_and(|id| log.abandon(id).is_ok())
        })
        .is_some_and(|done| done)
    }

    /// 0 locked, 1 available, 2 active, 3 completed, 4 failed, 5 abandoned, -1 unknown.
    #[func]
    pub fn quest_state(&self, name: StringName) -> i64 {
        let (Some(log), Some(content)) = (self.fresh_log(), current(&self.content)) else {
            return -1;
        };
        let state = content
            .quest(&name.to_string())
            .and_then(|id| log.borrow().state(id));
        state.map_or(-1, number)
    }

    /// How many quests are in a state (numbered as in `quest_state`).
    #[func]
    pub fn count_in_state(&self, state: i64) -> i64 {
        let Some(log) = self.fresh_log() else {
            return 0;
        };
        state_of(state).map_or(0, |wanted| whole(log.borrow().count(wanted)))
    }

    #[func]
    pub fn quest_progress(&self, name: StringName, objective: i64) -> i64 {
        let (Some(log), Some(content), Ok(objective)) = (
            self.fresh_log(),
            current(&self.content),
            u8::try_from(objective),
        ) else {
            return 0;
        };
        let count = content.quest(&name.to_string()).and_then(|id| {
            log.borrow()
                .progress(id, quest_core::ObjectiveId(objective))
        });
        count.map_or(0, i64::from)
    }

    #[func]
    pub fn objective_done(&self, name: StringName, objective: i64) -> bool {
        let (Some(log), Some(content), Ok(objective)) = (
            self.fresh_log(),
            current(&self.content),
            u8::try_from(objective),
        ) else {
            return false;
        };
        content.quest(&name.to_string()).is_some_and(|id| {
            log.borrow()
                .objective_done(id, quest_core::ObjectiveId(objective))
        })
    }

    /// Whether an objective is authored as hidden, so that the game keeps it out of sight.
    #[func]
    pub fn objective_hidden(&self, name: StringName, objective: i64) -> bool {
        let (Some(log), Some(content), Ok(objective)) = (
            self.fresh_log(),
            current(&self.content),
            u8::try_from(objective),
        ) else {
            return false;
        };
        content.quest(&name.to_string()).is_some_and(|id| {
            log.borrow()
                .objective_hidden(id, quest_core::ObjectiveId(objective))
        })
    }

    #[func]
    pub fn is_quest_ready(&self, name: StringName) -> bool {
        let (Some(log), Some(content)) = (self.fresh_log(), current(&self.content)) else {
            return false;
        };
        content
            .quest(&name.to_string())
            .is_some_and(|id| log.borrow().ready(id))
    }

    /// Tells the quests an event of the game happened, `amount` times.
    #[func]
    pub fn hear_event(&mut self, name: StringName, amount: i64) -> bool {
        let Some(amount) = times(amount) else {
            return false;
        };
        self.edit(|log, content| {
            content.event(&name.to_string()).is_some_and(|key| {
                log.hear(key, amount);
                true
            })
        })
        .is_some_and(|done| done)
    }

    /// Gives a number the quests follow (a count, a level) its value now.
    #[func]
    pub fn set_level(&mut self, name: StringName, value: i64) -> bool {
        let Ok(value) = i32::try_from(value) else {
            return false;
        };
        self.edit(|log, content| {
            content
                .level(&name.to_string())
                .is_some_and(|key| !Self::is_derived(content, key) && log.set_level(key, value))
        })
        .is_some_and(|done| done)
    }

    #[func]
    pub fn get_level(&self, name: StringName) -> i64 {
        let (Some(log), Some(content)) = (self.fresh_log(), current(&self.content)) else {
            return 0;
        };
        content
            .level(&name.to_string())
            .map_or(0, |key| i64::from(log.borrow().level(key)))
    }

    /// Reads how many of each item the bags hold into the levels that follow items.
    #[func]
    pub fn sync_items(&mut self) -> bool {
        // Marked first: with no bag ready it stays to be read when there is one.
        self.link.items_dirty.set(true);
        self.edit(|_, _| ()).is_some() && !self.link.items_dirty.get()
    }
}

#[godot_api]
impl INode for QuestJournal {
    fn ready(&mut self) {
        freeing::guard(&mut self.base_mut());
        let Some(content) = content() else {
            fail(&["RPG: install the content before a journal is ready."]);
            return;
        };
        let log = Rc::new(RefCell::new(QuestLog::new(Rc::clone(&content.book))));
        self.locate();
        let mut bridge = Bridge::new(ORIGIN);
        let watching = with_world(|world| {
            for (attribute, key) in &content.attribute_levels {
                bridge.watch_attribute(*attribute, *key);
            }
            for (name, key) in &content.tag_levels {
                if let Some(tag) = world.table().find(name) {
                    bridge.watch_tag(tag, *key);
                }
            }
        });
        if watching.is_err() {
            fail(&["RPG: the world is not installed, so the journal hears nothing of it."]);
        }
        self.bridge = Some(bridge);
        self.log = Some(log);
        self.said = announce::Said::of(&content);
        self.content = Some(content);
        self.attach();
        self.read_items_if_dirty();
        self.announce();
    }

    fn enter_tree(&mut self) {
        // Back in the tree after leaving it, maybe under another actor: the log stays.
        if self.log.is_some() {
            self.locate();
            self.attach();
            self.read_items_if_dirty();
        }
    }

    fn exit_tree(&mut self) {
        self.detach();
    }

    fn on_notification(&mut self, what: NodeNotification) {
        // Freed while the owner lives on: what it was told to hear is told to stop.
        if what == NodeNotification::PREDELETE {
            self.detach();
        }
    }

    fn process(&mut self, delta: f64) {
        // The bags at the paths are followed, and what changed in them is read before anything is
        // announced or asked.
        self.read_items_if_dirty();
        if let Some(log) = self.log.as_ref() {
            log.borrow_mut().tick(delta);
        }
        self.announce();
    }
}

#[cfg(test)]
mod tests {
    use super::times;

    #[test]
    fn an_event_that_happens_no_times_counts_nothing() {
        assert_eq!(times(3), Some(3));
        assert_eq!(times(0), None);
        assert_eq!(times(-1), None);
        assert_eq!(times(i64::MAX), None);
    }
}
