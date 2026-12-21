use crate::identity::{AttributeId, EntityId};
use crate::world::{Listener, ListenerId, Notice, World};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

pub const DEFAULT_LIMIT: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub attribute: AttributeId,
    pub from: f64,
    pub to: f64,
    /// Counts every change ever recorded, so a gap shows what was dropped.
    pub ordinal: u64,
}

impl Change {
    pub fn delta(&self) -> f64 {
        self.to - self.from
    }
}

struct Log {
    changes: VecDeque<Change>,
    recorded: u64,
    limit: usize,
}

/// The last changes of one entity's attributes, newest first when read.
pub struct AttributeHistory {
    log: RefCell<Log>,
}

impl AttributeHistory {
    pub fn new(limit: usize) -> Rc<Self> {
        let log = Log {
            changes: VecDeque::with_capacity(limit),
            recorded: 0,
            limit,
        };
        Rc::new(Self {
            log: RefCell::new(log),
        })
    }

    /// Record what happens to `entity` from now on; stop with `World::unlisten`.
    pub fn watch(
        world: &mut World,
        entity: EntityId,
        limit: usize,
    ) -> Option<(Rc<Self>, ListenerId)> {
        let history = Self::new(limit);
        let id = world.listen(entity, Rc::clone(&history) as Rc<dyn Listener>)?;
        Some((history, id))
    }

    pub fn record(&self, attribute: AttributeId, from: f64, to: f64) {
        let mut log = self.log.borrow_mut();
        let ordinal = log.recorded;
        log.recorded += 1;
        if log.limit == 0 {
            return;
        }
        if log.changes.len() >= log.limit {
            log.changes.pop_front();
        }
        log.changes.push_back(Change {
            attribute,
            from,
            to,
            ordinal,
        });
    }

    /// The newest `count` changes, newest first; all of them for zero.
    pub fn recent(&self, count: usize) -> Vec<Change> {
        let log = self.log.borrow();
        let wanted = if count == 0 { log.changes.len() } else { count };
        log.changes.iter().rev().take(wanted).copied().collect()
    }

    pub fn recent_for(&self, attribute: AttributeId) -> Vec<Change> {
        let all = self.recent(0);
        all.into_iter()
            .filter(|held| held.attribute == attribute)
            .collect()
    }

    pub fn len(&self) -> usize {
        self.log.borrow().changes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn recorded(&self) -> u64 {
        self.log.borrow().recorded
    }

    pub fn forget(&self) {
        let mut log = self.log.borrow_mut();
        log.changes.clear();
        log.recorded = 0;
    }
}

impl Listener for AttributeHistory {
    fn notify(&self, _: &mut World, _: EntityId, notice: &Notice) {
        if let Notice::AttributeChanged {
            attribute,
            old,
            new,
            ..
        } = notice
        {
            self.record(*attribute, *old, *new);
        }
    }
}
