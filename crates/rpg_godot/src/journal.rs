//! The node that keeps one entity's quests.
//!
//! Every function is one call of `quest_core` on this node's log, by the names
//! the game declared. What the entity's tags and attributes do reaches the log
//! through the bridge of `quest_core::gas`, as levels the game named.

use crate::bag::ItemBag;
use crate::content::{Content, content, current, fail, whole};
use gas_core::signals::Origin;
use gas_godot::{AbilitySystemComponent, find_for_node, with_world};
use godot::classes::notify::NodeNotification;
use godot::classes::{INode, Node};
use godot::prelude::*;
use quest_core::gas::Bridge;
use quest_core::{Notice, QuestId, QuestLog, QuestState};
use std::cell::RefCell;
use std::rc::Rc;
use watch::Link;

mod watch;

/// The marker the quests put on the events their rewards raise.
const ORIGIN: Origin = Origin(0x5155);

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct QuestJournal {
    base: Base<Node>,
    /// The bag whose items the quests count and whose room the rewards use.
    #[export]
    bag: NodePath,
    log: Option<Rc<RefCell<QuestLog>>>,
    content: Option<Rc<Content>>,
    bridge: Option<Bridge>,
    owner: Option<gas_core::identity::EntityId>,
    link: Link,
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

impl QuestJournal {
    fn bag_node(&self) -> Option<Gd<ItemBag>> {
        self.base()
            .get_node_or_null(&self.bag)?
            .try_cast::<ItemBag>()
            .ok()
    }

    /// Runs `work` on the log, then tells listeners what it did.
    fn edit<R>(&mut self, work: impl FnOnce(&mut QuestLog, &Content) -> R) -> Option<R> {
        let (Some(log), Some(content)) = (self.log.clone(), current(&self.content)) else {
            fail(&["RPG: the journal is not ready, or no content is installed."]);
            return None;
        };
        let result = work(&mut log.borrow_mut(), &content);
        self.announce();
        Some(result)
    }

    /// Tells listeners what happened in the log since last asked.
    pub(crate) fn announce(&mut self) {
        let (Some(log), Some(content)) = (self.log.clone(), current(&self.content)) else {
            return;
        };
        let mut notices = Vec::new();
        log.borrow_mut().take_notices(&mut notices);
        for notice in notices {
            match notice {
                Notice::State(id, state) => {
                    let name = StringName::from(content.quest_name(id));
                    self.signals()
                        .quest_state_changed()
                        .emit(&name, number(state));
                }
                Notice::Progress(id, objective, count) => {
                    let name = StringName::from(content.quest_name(id));
                    self.signals().objective_progressed().emit(
                        &name,
                        i64::from(objective.0),
                        i64::from(count),
                    );
                }
                Notice::ObjectiveDone(id, objective) => {
                    let name = StringName::from(content.quest_name(id));
                    self.signals()
                        .objective_completed()
                        .emit(&name, i64::from(objective.0));
                }
                Notice::Ready(id) => {
                    let name = StringName::from(content.quest_name(id));
                    self.signals().quest_ready().emit(&name);
                }
            }
        }
    }

    /// A dialogue or a game asks to take a quest by number.
    pub(crate) fn accept_id(&mut self, id: QuestId) -> bool {
        self.edit(|log, _| log.accept(id).is_ok())
            .is_some_and(|done| done)
    }

    pub(crate) fn hear_id(&mut self, key: quest_core::EventKey) {
        self.edit(|log, _| log.hear(key, 1));
    }

    pub(crate) fn log(&self) -> Option<Rc<RefCell<QuestLog>>> {
        self.log.clone()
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

    /// Hands in a finished quest: the reward is paid in one step, or nothing changes.
    #[func]
    pub fn turn_in_quest(&mut self, name: StringName) -> bool {
        let (Some(content), Some(mut bag), Some(owner)) =
            (current(&self.content), self.bag_node(), self.owner)
        else {
            fail(&["RPG: the journal needs its bag and its entity to pay a reward."]);
            return false;
        };
        let Some(id) = content.quest(&name.to_string()) else {
            return false;
        };
        let mut lost = 0;
        let done = self
            .edit(|log, content| {
                let mut at_bag = bag.bind_mut();
                let Some(inventory) = at_bag.inventory.as_mut() else {
                    return false;
                };
                let paid = log.turn_in(id, |reward| {
                    let Some(reward) = reward else {
                        return Ok(());
                    };
                    let paying = with_world(|world| {
                        content.rewards.pay(reward, ORIGIN, world, owner, inventory)
                    });
                    match paying {
                        Ok(Ok(paid)) => {
                            lost = paid.events_lost;
                            Ok(())
                        }
                        _ => Err(()),
                    }
                });
                paid.is_ok()
            })
            .is_some_and(|done| done);
        if done {
            self.resync();
            bag.signals().items_changed().emit();
            if lost > 0 {
                self.signals().reward_events_lost().emit(&name, whole(lost));
            }
        }
        done
    }

    /// 0 locked, 1 available, 2 active, 3 completed, 4 failed, 5 abandoned, -1 unknown.
    #[func]
    pub fn quest_state(&self, name: StringName) -> i64 {
        let (Some(log), Some(content)) = (self.log.as_ref(), current(&self.content)) else {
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
        let Some(log) = self.log.as_ref() else {
            return 0;
        };
        let wanted = [
            QuestState::Locked,
            QuestState::Available,
            QuestState::Active,
            QuestState::Completed,
            QuestState::Failed,
            QuestState::Abandoned,
        ]
        .into_iter()
        .find(|held| number(*held) == state);
        wanted.map_or(0, |wanted| whole(log.borrow().count(wanted)))
    }

    #[func]
    pub fn quest_progress(&self, name: StringName, objective: i64) -> i64 {
        let (Some(log), Some(content), Ok(objective)) = (
            self.log.as_ref(),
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
            self.log.as_ref(),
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

    #[func]
    pub fn is_quest_ready(&self, name: StringName) -> bool {
        let (Some(log), Some(content)) = (self.log.as_ref(), current(&self.content)) else {
            return false;
        };
        content
            .quest(&name.to_string())
            .is_some_and(|id| log.borrow().ready(id))
    }

    /// Tells the quests an event of the game happened, `amount` times.
    #[func]
    pub fn hear_event(&mut self, name: StringName, amount: i64) -> bool {
        let Ok(amount) = i32::try_from(amount) else {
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
        let (Some(log), Some(content)) = (self.log.as_ref(), current(&self.content)) else {
            return 0;
        };
        content
            .level(&name.to_string())
            .map_or(0, |key| i64::from(log.borrow().level(key)))
    }

    /// Reads how many of each item the bag holds into the levels that follow items.
    #[func]
    pub fn sync_items(&mut self) -> bool {
        let Some(bag) = self.bag_node() else {
            return false;
        };
        let at_bag = bag.bind();
        let Some(inventory) = at_bag.inventory.as_ref() else {
            return false;
        };
        let done = self.edit(|log, content| {
            quest_core::gas::Bridge::sync_items(log, inventory, &content.item_levels);
        });
        done.is_some()
    }

    #[func]
    pub fn save_bytes(&self) -> PackedByteArray {
        let bytes = self
            .log
            .as_ref()
            .and_then(|log| log.borrow().to_bytes().ok());
        bytes.map_or_else(PackedByteArray::new, PackedByteArray::from)
    }

    #[func]
    pub fn load_bytes(&mut self, bytes: PackedByteArray) -> bool {
        let Some(content) = current(&self.content) else {
            return false;
        };
        let Some(log) = self.log.as_ref() else {
            return false;
        };
        let log = Rc::clone(log);
        let Ok(mut loaded) = QuestLog::from_bytes(Rc::clone(&content.book), bytes.as_slice())
        else {
            return false;
        };
        if log.borrow().would_repay(&loaded) {
            fail(&[
                "RPG: the saved journal is from before a reward was paid; load the whole game.",
            ]);
            return false;
        }
        // What was saved is not what the owner is now: the levels that follow it are read again
        // before the record is taken, and a source that cannot be read refuses the record.
        let (Some(owner), Some(bridge), Some(bag)) =
            (self.owner, self.bridge.as_ref(), self.bag_node())
        else {
            return false;
        };
        if !Self::read_world(bridge, &mut loaded, owner) {
            fail(&["RPG: the saved journal could not be checked against its owner."]);
            return false;
        }
        let read = {
            let at_bag = bag.bind();
            at_bag.inventory.as_ref().map(|inventory| {
                quest_core::gas::Bridge::sync_items(&mut loaded, inventory, &content.item_levels);
            })
        };
        if read.is_none() {
            return false;
        }
        *log.borrow_mut() = loaded;
        self.announce();
        true
    }
}

#[godot_api]
impl INode for QuestJournal {
    fn ready(&mut self) {
        let Some(content) = content() else {
            fail(&["RPG: install the content before a journal is ready."]);
            return;
        };
        let log = Rc::new(RefCell::new(QuestLog::new(Rc::clone(&content.book))));
        let node = self.base().clone().upcast::<Node>();
        let component: Option<Gd<AbilitySystemComponent>> = find_for_node(&node);
        self.owner = component.and_then(|node| node.bind().entity());
        if self.owner.is_some() {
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
        } else {
            fail(&["RPG: the journal found no AbilitySystemComponent to listen to."]);
        }
        self.log = Some(log);
        self.content = Some(content);
        self.attach();
        self.wire_bag();
        self.announce();
    }

    fn enter_tree(&mut self) {
        // Back in the tree after leaving it: the listener is made again, the log stays.
        if self.log.is_some() {
            self.attach();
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
        // The bag changed since: its items are read before anything is announced or asked.
        self.read_items_if_dirty();
        if let Some(log) = self.log.as_ref() {
            log.borrow_mut().tick(delta);
        }
        self.announce();
    }
}
