//! What warmed calls ask of the Rust allocator, among them the reads a gauge makes every
//! frame. Only the blocks of this library are counted: what the engine allocates is not seen.

use gas_godot::AbilitySystemComponent;
use godot::prelude::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

static MADE: AtomicU64 = AtomicU64::new(0);

/// Calls made before counting, so that what is kept between calls exists.
const WARMUP: usize = 8;
pub const MEASURED: usize = 64;

struct Counting;

// SAFETY: every request is handed to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        MADE.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        MADE.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static COUNTER: Counting = Counting;

/// The blocks asked for since the library was loaded.
pub fn asked() -> u64 {
    MADE.load(Ordering::Relaxed)
}

/// The blocks asked for while `work` runs its measured times, after it has run its warmup
/// times so that what is kept between runs exists.
pub fn made(mut work: impl FnMut()) -> u64 {
    for _ in 0..WARMUP {
        work();
    }
    let before = asked();
    for _ in 0..MEASURED {
        work();
    }
    asked() - before
}

/// The blocks asked for by warmed reads by name: of the cooldown of `Charge`, which runs,
/// and of an attribute, a tag, an effect and an ability.
pub fn reading(asc: &AbilitySystemComponent) -> u64 {
    let [ability, attribute, tag, effect] =
        ["Charge", "Health", "Cooldown.Charge", "Cooling"].map(StringName::from);
    let read = || {
        let running = asc.cooldown_remaining(ability.clone()) > 0.0
            && asc.cooldown_duration(ability.clone()) > 0.0
            && asc.cooldown_turns(ability.clone()) == 0;
        let held = asc.has_tag(tag.clone())
            && asc.tag_count(tag.clone()) == 1
            && asc.has_effect(effect.clone())
            && asc.has_ability(ability.clone())
            && !asc.can_activate_ability(ability.clone());
        let worth =
            asc.get_attribute(attribute.clone()) == asc.get_base_attribute(attribute.clone());
        running && held && worth
    };
    let mut told = true;
    let made = made(|| told &= read());
    // A read that answered wrong counts as one that cost.
    if told { made } else { u64::MAX }
}
