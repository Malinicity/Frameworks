//! A warmed aimed activation of a dialogue asks the allocator for nothing.
#![cfg(feature = "quest")]

use dialogue_core::bridge::{Keys, Stage};
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, EntitySetup, Flow, GrantOptions, Limits, World,
    WorldConfig,
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::rc::Rc;

thread_local! {
    static MADE: Cell<u64> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: every request is handed to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = MADE.try_with(|made| made.set(made.get() + 1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let _ = MADE.try_with(|made| made.set(made.get() + 1));
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static COUNTER: Counting = Counting;

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

struct Once;

impl Ability for Once {
    fn activate(&self, _: &mut AbilityCx<'_>) -> Flow {
        Flow::Returned
    }
}

#[test]
fn a_warmed_aim_asks_for_nothing() {
    let mut declared = TagDeclarations::default();
    assert!(declared.add("Talk.Aimed").is_ok());
    let Ok(mut table) = TagTable::build(&declared) else {
        panic!("tags");
    };
    let Ok(tag) = table.intern("Talk.Aimed") else {
        panic!("tag");
    };
    let definition = Rc::new(AbilityDefinition::new(Rc::new(|| {
        Some(Box::new(Once) as Box<dyn Ability>)
    })));
    let keys = Keys {
        tags: vec![tag],
        abilities: vec![Rc::clone(&definition)],
    };
    let Ok(mut world) = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(Still),
    }) else {
        panic!("world");
    };
    let (Ok(owner), Ok(target)) = (
        world.spawn(&EntitySetup::default()),
        world.spawn(&EntitySetup::default()),
    ) else {
        panic!("entities");
    };
    assert!(
        world
            .grant(owner, &definition, GrantOptions::default())
            .is_ok()
    );
    let mut stage = Stage {
        world: &mut world,
        owner,
        keys: &keys,
        inventory: None,
        quests: None,
    };
    for _ in 0..8 {
        assert_eq!(stage.aim(0, 0, target), Ok(()));
    }
    let before = MADE.with(Cell::get);
    for _ in 0..64 {
        assert_eq!(stage.aim(0, 0, target), Ok(()));
    }
    assert_eq!(MADE.with(Cell::get) - before, 0);
}
