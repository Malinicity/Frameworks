//! What a debugger reads of the ability systems while its inspector is shown:
//! a bounded reading, detached from the world, written into a table of the
//! game library after an ability system has had its step, when the world is at
//! no work. Nothing is written or kept until the debugger says it is shown. A
//! debug build only: a release build has no module, no table and no call.

mod page;
mod read;
mod receipts;
#[cfg(test)]
mod tests;

use crate::host::components;
use crate::{AbilitySystemComponent, library, with_world};
use gas_core::identity::EntityId;
use gas_core::world::{Notice, World};
use godot::prelude::*;
use page::Page;
use receipts::Receipts;
use std::cell::RefCell;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering, fence};
use std::time::{Duration, Instant};

/// The bytes of one reading.
const CAPACITY: usize = 32 * 1024;
/// How often it is written again while it is shown.
const PERIOD: Duration = Duration::from_millis(100);
/// The most ability systems listed.
const SYSTEMS: usize = 32;

/// The table the debugger reads. The library of the game holds the one there
/// is, so that its symbols name it.
#[repr(C)]
pub struct Inspection {
    /// Written by the debugger: whether the inspector is shown.
    shown: AtomicU64,
    /// Written by the debugger: the instance asked for, 0 for the first system.
    instance: AtomicU64,
    capacity: u64,
    /// How many times the text was begun or ended: odd while it is written.
    sequence: AtomicU64,
    length: AtomicU64,
    /// The node of the system the lists are of.
    system: AtomicU64,
    text: [AtomicU8; CAPACITY],
}

impl Inspection {
    pub const fn new() -> Self {
        Self {
            shown: AtomicU64::new(0),
            instance: AtomicU64::new(0),
            capacity: CAPACITY as u64,
            sequence: AtomicU64::new(0),
            length: AtomicU64::new(0),
            system: AtomicU64::new(0),
            text: [const { AtomicU8::new(0) }; CAPACITY],
        }
    }

    /// The instance asked for, while the inspector is shown.
    fn asked(&self) -> Option<u64> {
        let shown = self.shown.load(Ordering::Acquire) != 0;
        shown.then(|| self.instance.load(Ordering::Acquire))
    }

    fn write(&self, system: u64, text: &str) {
        let sequence = self.sequence.load(Ordering::Relaxed);
        self.sequence
            .store(sequence.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        for (to, byte) in self.text.iter().zip(text.bytes()) {
            to.store(byte, Ordering::Relaxed);
        }
        let length = text.len().min(CAPACITY) as u64;
        self.length.store(length, Ordering::Relaxed);
        self.system.store(system, Ordering::Relaxed);
        self.sequence
            .store(sequence.wrapping_add(2), Ordering::Release);
    }
}

impl Default for Inspection {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Default)]
struct State {
    table: Option<&'static Inspection>,
    /// The frame last looked at, and when the next reading is due.
    frame: u64,
    next: Option<Instant>,
    instance: u64,
    /// What was last written.
    last: (u64, String),
    receipts: Receipts,
}

impl State {
    fn due(&mut self, frame: u64, instance: u64) -> bool {
        if self.frame == frame {
            return false;
        }
        self.frame = frame;
        let now = Instant::now();
        if instance == self.instance && self.next.is_some_and(|next| now < next) {
            return false;
        }
        (self.instance, self.next) = (instance, Some(now + PERIOD));
        true
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn table() -> Option<&'static Inspection> {
    STATE.with_borrow(|state| state.table)
}

/// Write the readings a debugger asks for into `table`.
pub fn inspect(table: &'static Inspection) {
    STATE.with_borrow_mut(|state| state.table = Some(table));
}

/// The world is gone, and what was read of it. The table stays the one the
/// library of the game holds.
pub(crate) fn forget() {
    STATE.with_borrow_mut(|state| {
        let table = state.table;
        *state = State {
            table,
            ..State::default()
        };
    });
}

/// An ability system had its step in frame number `frame`.
pub(crate) fn look(frame: u64) {
    let Some(table) = table() else {
        return;
    };
    let Some(instance) = table.asked() else {
        STATE.with_borrow_mut(|state| state.receipts.clear());
        return;
    };
    if STATE.with_borrow_mut(|state| state.due(frame, instance)) {
        take(table, instance);
    }
}

/// The world told the node of `entity` something.
pub(crate) fn heard(world: &World, entity: EntityId, notice: &Notice) {
    if table().and_then(Inspection::asked).is_none() {
        return;
    }
    let library = library();
    STATE.with_borrow_mut(|state| {
        let receipts = &mut state.receipts;
        receipts.heard(world, library.as_deref(), entity, notice);
    });
}

struct System {
    entity: EntityId,
    node: Gd<Node>,
}

impl System {
    fn id(&self) -> u64 {
        self.node.instance_id().to_i64().cast_unsigned()
    }

    /// Its owner, or itself without one.
    fn name(&self) -> String {
        let owner = self.node.get_parent();
        let name = owner.map_or_else(|| self.node.get_name(), |owner| owner.get_name());
        name.to_string()
    }
}

/// The ability systems there are, the oldest first.
fn systems() -> Vec<System> {
    let mut found: Vec<System> = components()
        .into_iter()
        .filter_map(|(entity, id)| {
            let held = Gd::<AbilitySystemComponent>::try_from_instance_id(id).ok()?;
            let node = held.upcast::<Node>();
            Some(System { entity, node })
        })
        .collect();
    found.sort_by_key(System::id);
    found
}

/// The system `instance` stands for: itself, the owner of it, a child of it or
/// a node beside it under one owner.
fn chosen(systems: &[System], instance: u64) -> Option<&System> {
    if instance == 0 {
        return systems.first();
    }
    let owner = |system: &System| {
        let owner = system.node.get_parent();
        owner.map(|owner| owner.instance_id().to_i64().cast_unsigned())
    };
    let found = systems.iter().find(|system| system.id() == instance);
    let found = found.or_else(|| {
        let mut all = systems.iter();
        all.find(|system| owner(system) == Some(instance))
    });
    found.or_else(|| {
        let id = InstanceId::try_from_i64(instance.cast_signed())?;
        let above = Gd::<Node>::try_from_instance_id(id).ok()?.get_parent()?;
        let above = above.instance_id().to_i64().cast_unsigned();
        let mut all = systems.iter();
        let child = all.find(|system| system.id() == above);
        let mut all = systems.iter();
        child.or_else(|| all.find(|system| owner(system) == Some(above)))
    })
}

fn take(table: &'static Inspection, instance: u64) {
    let systems = systems();
    let shown = chosen(&systems, instance);
    let listed: Vec<Vec<String>> = systems
        .iter()
        .take(SYSTEMS)
        .map(|system| vec![system.id().to_string(), system.name()])
        .collect();
    let receipts = STATE.with_borrow_mut(|state| {
        let there = |entity| systems.iter().any(|system| system.entity == entity);
        state.receipts.keep(there);
        shown.map(|shown| state.receipts.of(shown.entity))
    });
    let library = library();
    let read = with_world(|world| {
        let mut page = Page::new(CAPACITY);
        let total = systems.len() as u64;
        page.list("S", read::LISTS + 1, SYSTEMS, total, listed);
        if let Some((system, receipts)) = shown.zip(receipts) {
            read::lists(
                &mut page,
                world,
                library.as_deref(),
                system.entity,
                receipts,
            );
        }
        page.into_text()
    });
    let Ok(text) = read else {
        // At work: the next frame tries again.
        STATE.with_borrow_mut(|state| state.next = None);
        return;
    };
    let reading = (shown.map_or(0, System::id), text);
    STATE.with_borrow_mut(|state| {
        if state.last != reading {
            table.write(reading.0, &reading.1);
            state.last = reading;
        }
    });
}
