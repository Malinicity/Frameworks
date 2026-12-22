//! What the compiler writes for a tree, compiled and run. The compiler's test
//! keeps `generated/trees.rs` equal to what it writes.

#![cfg(feature = "gas")]

mod written {
    include!("generated/trees.rs");
}

use dialogue_core::Action;
use gas_core::identity::EntityId;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{EntitySetup, Limits, World, WorldConfig};
use states_core::{
    Actor, Board, Compiled, CompiledTree, Duty, EventId, GasScope, Holdings, Instance, StateId,
};
use std::error::Error;

type Outcome = Result<(), Box<dyn Error>>;

struct Quiet;

impl RandomSource for Quiet {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

fn actor(world: &mut World, owner: EntityId) -> Actor<'_> {
    Actor {
        gas: world,
        owner: Some(owner),
        holdings: None,
    }
}

fn table() -> Result<TagTable, &'static str> {
    let mut declared = TagDeclarations::default();
    written::state_tags(&mut declared).ok_or("the tags")?;
    TagTable::build(&declared).map_err(|_| "the table")
}

#[test]
fn the_written_guard_fights_while_it_can_and_dies_from_anywhere() -> Outcome {
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: table()?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    let table = table()?;
    let fight = table.find("Can.Fight").ok_or("no tag")?;
    let combat = table.find("State.Combat").ok_or("no tag")?;
    let code = written::TREES.first().ok_or("no tree")?;
    let bound = Compiled::bind(*code, &table)?;
    let mut guard: CompiledTree =
        Instance::with_scope(bound, Board::default(), 0, GasScope::default());

    let leaf = |guard: &CompiledTree| guard.active().last().copied();
    let held = |world: &World| world.tags(owner).map(|tags| tags.count_exact(combat));
    let (die, engage) = (EventId(0), EventId(1));
    guard.start(&mut actor(&mut world, owner))?;
    assert_eq!(leaf(&guard), Some(StateId(1)), "idle");
    guard.post(engage)?;
    let report = guard.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(report.unhandled, Some(engage), "it cannot fight yet");

    world.add_tag(owner, fight);
    guard.post(engage)?;
    guard.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(leaf(&guard), Some(StateId(3)), "attack");
    assert_eq!(held(&world), Some(1));
    let news: Vec<_> = guard.memory_mut().news().collect();
    assert_eq!(news, [(StateId(3), 0, Some(0))]);

    assert!(guard.memory_mut().complete(0, true));
    guard.tick(0.1, &mut actor(&mut world, owner))?;
    guard.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(leaf(&guard), Some(StateId(4)), "recover");
    assert_eq!(held(&world), Some(1), "still in combat");
    guard.tick(0.5, &mut actor(&mut world, owner))?;
    guard.tick(0.0, &mut actor(&mut world, owner))?;
    assert_eq!(leaf(&guard), Some(StateId(3)), "attack again");

    guard.post(die)?;
    guard.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(leaf(&guard), Some(StateId(5)), "dead");
    assert_eq!(held(&world), Some(0));
    Ok(())
}

struct Pocket;

impl Holdings for Pocket {
    fn item_count(&self, key: u32) -> i64 {
        i64::from(key == 0)
    }
    fn quest_state(&self, _: u32) -> u8 {
        0
    }
}

#[test]
fn the_written_chest_opens_only_with_its_key_and_says_what_it_does() -> Outcome {
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: table()?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    let code = written::TREES.get(1).ok_or("no chest")?;
    let bound = Compiled::bind(*code, &table()?)?;
    let mut chest: CompiledTree =
        Instance::with_scope(bound, Board::default(), 0, GasScope::default());
    let (open, opened) = (EventId(0), StateId(2));
    chest.start(&mut actor(&mut world, owner))?;
    chest.post(open)?;
    let report = chest.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(report.unhandled, Some(open), "no key");

    chest.post(open)?;
    let mut held = actor(&mut world, owner);
    held.holdings = Some(&Pocket);
    chest.tick(0.1, &mut held)?;
    assert_eq!(chest.active().last(), Some(&opened));
    let asked: Vec<_> = chest.memory_mut().news().collect();
    assert_eq!(asked, [(opened, 0, None), (opened, 1, None)]);
    let take = Action::TakeItem { key: 0, count: 1 };
    assert_eq!(code.duty(opened, 0), Some(Duty::Act(take)));
    assert_eq!(code.duty(opened, 1), Some(Duty::Act(Action::StartQuest(0))));
    assert_eq!(code.duty(opened, 2), None);
    Ok(())
}
