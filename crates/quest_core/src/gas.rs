//! Quests hearing `gas_core`: gameplay events (with the tags above them) and
//! the counts of tags and attributes as levels.

use crate::ids::{EventKey, LevelKey};
use crate::log::QuestLog;
use gas_core::identity::{AttributeId, EntityId};
use gas_core::signals::{EventData, Origin};
use gas_core::tags::{TagId, TagNotice, TagTable};
use gas_core::world::{Listener, Notice, World};
use std::cell::RefCell;
use std::rc::Rc;

/// Maps what `gas_core` says to the keys quests are written with.
#[derive(Clone, Debug)]
pub struct Bridge {
    /// Marks the events the quests themselves raise; they are not counted.
    origin: Origin,
    tags: Vec<(TagId, LevelKey)>,
    attributes: Vec<(AttributeId, LevelKey)>,
}

impl Bridge {
    #[must_use]
    pub fn new(origin: Origin) -> Self {
        Self {
            origin,
            tags: Vec::new(),
            attributes: Vec::new(),
        }
    }

    #[must_use]
    pub fn origin(&self) -> Origin {
        self.origin
    }

    /// The key of the event the game names by the row it has in its table, apart from every
    /// tag's key.
    #[must_use]
    pub const fn local_event(row: u32) -> Option<EventKey> {
        if row >= 0x8000_0000 {
            return None;
        }
        Some(EventKey(0x8000_0000 | row))
    }

    /// The key an objective uses for events of this tag.
    #[must_use]
    pub fn event_key(tag: TagId) -> EventKey {
        EventKey(tag.index())
    }

    /// The count of this tag on the owner is the level `key`.
    pub fn watch_tag(&mut self, tag: TagId, key: LevelKey) {
        self.tags.push((tag, key));
    }

    /// The current value of this attribute, rounded down, is the level `key`.
    pub fn watch_attribute(&mut self, attribute: AttributeId, key: LevelKey) {
        self.attributes.push((attribute, key));
    }

    /// Counts an event for the tag and every tag above it, unless the quests raised it.
    pub fn hear(&self, log: &mut QuestLog, table: &TagTable, event: &EventData) {
        if event.origin == Some(self.origin) {
            return;
        }
        for tag in table.family(event.tag) {
            log.hear(Self::event_key(tag), 1);
        }
    }

    /// Follows a change of a watched tag count or attribute.
    pub fn follow(&self, log: &mut QuestLog, notice: &Notice) {
        match notice {
            Notice::Tag(TagNotice::CountChanged(tag, count)) => {
                for (watched, key) in &self.tags {
                    if watched == tag {
                        log.set_level(*key, whole(*count));
                    }
                }
            }
            Notice::AttributeChanged { attribute, new, .. } => {
                for (watched, key) in &self.attributes {
                    if watched == attribute {
                        log.set_level(*key, floor(*new));
                    }
                }
            }
            _ => {}
        }
    }

    /// Reads every watched level now; call it when a log is made or restored.
    pub fn sync(&self, log: &mut QuestLog, world: &World, owner: EntityId) {
        if let Some(counts) = world.tags(owner) {
            for (tag, key) in &self.tags {
                log.set_level(*key, whole(counts.count(*tag)));
            }
        }
        if let Some(attributes) = world.attributes(owner) {
            for (attribute, key) in &self.attributes {
                if let Some(value) = attributes.current(*attribute) {
                    log.set_level(*key, floor(value));
                }
            }
        }
    }
}

fn whole(count: u32) -> i32 {
    let Ok(number) = i32::try_from(count) else {
        return i32::MAX;
    };
    number
}

fn floor(value: f64) -> i32 {
    value
        .floor()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

/// Feeds a log from the notices of its owner. A notice that arrives while the
/// log is busy (a reward that raises events, say) is the log hearing itself
/// and is dropped on purpose.
pub struct QuestListener {
    log: Rc<RefCell<QuestLog>>,
    bridge: Bridge,
}

impl QuestListener {
    #[must_use]
    pub fn new(log: Rc<RefCell<QuestLog>>, bridge: Bridge) -> Self {
        Self { log, bridge }
    }
}

impl Listener for QuestListener {
    fn notify(&self, world: &mut World, _: EntityId, notice: &Notice) {
        let Ok(mut log) = self.log.try_borrow_mut() else {
            return;
        };
        match notice {
            Notice::GameplayEvent(event) => self.bridge.hear(&mut log, world.table(), event),
            other => self.bridge.follow(&mut log, other),
        }
    }
}

#[cfg(feature = "inventory")]
impl Bridge {
    /// Sets the level `key` to the units held of each item prototype; call it
    /// after the inventory changes.
    pub fn sync_items(
        log: &mut QuestLog,
        inventory: &inventory_core::Inventory,
        items: &[(inventory_core::ItemProtoId, LevelKey)],
    ) {
        Self::sync_item_counts(log, items, |proto| inventory.count_of(proto));
    }

    /// As `sync_items` for items kept in more than one place: `held` answers the units
    /// of a prototype over all of them, so that each level moves once, to the total.
    pub fn sync_item_counts(
        log: &mut QuestLog,
        items: &[(inventory_core::ItemProtoId, LevelKey)],
        mut held: impl FnMut(inventory_core::ItemProtoId) -> u32,
    ) {
        for (proto, key) in items {
            log.set_level(*key, whole(held(*proto)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Bridge;

    /// An event named by its row is never the key of a tag, whatever the number of tags.
    #[test]
    fn a_local_event_never_meets_the_key_of_a_tag() {
        let first = Bridge::local_event(1);
        assert_ne!(first.map(|key| key.0), Some(1));
        assert_ne!(first.map(|key| key.0), Some(101));
        assert!(first.is_some_and(|key| key.0 >= 0x8000_0000));
        assert_ne!(Bridge::local_event(1), Bridge::local_event(2));
        assert_eq!(Bridge::local_event(0x8000_0000), None);
    }
}
