//! What the compiler writes for a tree, compiled and run. The compiler's test
//! keeps `generated/trees.rs` equal to what it writes.

#![cfg(feature = "gas")]

mod written {
    include!("generated/trees.rs");
}
#[path = "cases/sight.rs"]
mod sight;

use dialogue_core::Action;
use gas_core::attributes::{AttributeDeclaration, AttributeRules, SetDefinition, SetId};
use gas_core::effects::{DurationPolicy, EffectDefinition};
use gas_core::identity::{AttributeId, EntityId};
use gas_core::library::Library;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{EntitySetup, Limits, World, WorldConfig};
use states_core::query::{Asked, Costs, Point, Probe, Profile, Queries, Unavailable, distance};
use states_core::{
    Actor, BindError, Board, Compiled, CompiledTree, Derived, Duty, EventId, GasScope, Holdings,
    Instance, Reads, StateId, Value,
};
use std::error::Error;
use std::rc::Rc;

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
        observed: Default::default(),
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

/// Open ground with one foe ten ahead: everything is seen, stood on and near.
struct Field;

impl Probe for Field {
    fn visible(&mut self, _: u32, _: [f64; 3], _: [f64; 3]) -> Result<bool, Unavailable> {
        Ok(true)
    }
    fn overlaps(&mut self, _: u32, _: [f64; 3], _: f64) -> Result<bool, Unavailable> {
        Ok(false)
    }
    fn project(&mut self, at: [f64; 3]) -> Result<Option<[f64; 3]>, Unavailable> {
        Ok(Some(at))
    }
    fn path_cost(&mut self, from: [f64; 3], to: [f64; 3]) -> Result<Option<f64>, Unavailable> {
        Ok(Some(distance(from, to)))
    }
    fn targets(&mut self, found: &mut [[f64; 3]]) -> Result<usize, Unavailable> {
        if let Some(first) = found.first_mut() {
            *first = [0.0, 0.0, 10.0];
        }
        Ok(1)
    }
}

#[test]
fn the_written_scout_asks_for_its_query_and_the_query_ranks_places() -> Outcome {
    let code = written::QUERIES.first().ok_or("no query")?;
    assert_eq!((code.name(), code.about()), ("Flank", "foes"));
    let profile = Profile {
        slots: 1,
        budget: 64,
        costs: Costs::FIXTURE,
    };
    let mut queries = Queries::new(1, profile).ok_or("the service")?;
    let asked = Asked {
        owner: 1,
        origin: [0.0; 3],
        yaw: 0.0,
        target: [0.0, 0.0, 5.0],
        seed: 0,
    };
    let handle = queries.request(*code, asked).map_err(|_| "refused")?;
    for _ in 0..512 {
        queries.advance(&mut Field);
    }
    let mut points = [Point::default(); 8];
    let found = queries.take(handle, &mut points).map_err(|_| "not ready")?;
    assert_eq!(found, 3);
    let kept = points.get(..3).ok_or("three points")?;
    assert!(kept.is_sorted_by(|a, b| a.score >= b.score), "{kept:?}");

    let table = table()?;
    let code = written::TREES.get(2).ok_or("no scout")?;
    let bound = Compiled::bind(*code, &table)?;
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    let mut scout: CompiledTree =
        Instance::with_scope(bound, Board::default(), 0, GasScope::default());
    scout.start(&mut actor(&mut world, owner))?;
    let asked: Vec<_> = scout.memory_mut().news().collect();
    assert_eq!(asked, [(StateId(0), 0, None)]);
    assert_eq!(code.duty(StateId(0), 0), Some(Duty::Query("Flank", None)));
    Ok(())
}

#[test]
fn a_rule_that_reselects_enters_its_active_target_again() -> Outcome {
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: table()?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    let code = written::TREES.get(7).ok_or("no watch")?;
    let bound = Compiled::bind(*code, &table()?)?;
    let mut watch: CompiledTree =
        Instance::with_scope(bound, Board::default(), 0, GasScope::default());
    let (check, fine, hurt) = (EventId(0), StateId(1), StateId(2));
    let mut held = actor(&mut world, owner);
    held.holdings = Some(&Pocket);
    watch.start(&mut held)?;
    watch.tick(0.1, &mut held)?;
    let entered: Vec<_> = watch.memory_mut().news().collect();
    assert_eq!(entered, [(fine, 0, None)]);
    watch.post(check)?;
    watch.tick(0.1, &mut held)?;
    assert_eq!(watch.active().last(), Some(&fine));
    let entered: Vec<_> = watch.memory_mut().news().collect();
    assert_eq!(entered, [(fine, 0, None)], "left and entered again");
    // Without the item the state is not to be entered, so the next rule runs.
    held.holdings = None;
    watch.post(check)?;
    watch.tick(0.1, &mut held)?;
    assert_eq!(watch.active().last(), Some(&hurt));
    Ok(())
}

#[test]
fn a_rule_at_once_answers_within_the_tick_that_entered_its_state() -> Outcome {
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: table()?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    let table = table()?;
    let key = table.find("Has.Key").ok_or("no tag")?;
    let code = written::TREES
        .iter()
        .find(|code| code.name() == "Door")
        .ok_or("no door")?;
    let bound = Compiled::bind(*code, &table)?;
    let mut door: CompiledTree =
        Instance::with_scope(bound, Board::default(), 0, GasScope::default());
    let knock = EventId(0);
    let (shut, open, refused) = (StateId(1), StateId(3), StateId(4));
    for (holds, leaf) in [(false, refused), (true, open)] {
        if holds {
            world.add_tag(owner, key);
        }
        door.stop(&mut actor(&mut world, owner));
        door.start(&mut actor(&mut world, owner))?;
        assert_eq!(door.active().last(), Some(&shut));
        door.post(knock)?;
        let report = door.tick(0.1, &mut actor(&mut world, owner))?;
        assert_eq!(report.transitions, 2, "sorted and answered at once");
        assert_eq!(door.active().last(), Some(&leaf));
    }
    Ok(())
}

#[test]
fn written_variables_count_gate_a_state_and_are_saved() -> Outcome {
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: table()?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    let code = written::TREES
        .iter()
        .find(|code| code.name() == "Counter")
        .ok_or("no counter")?;
    let names: Vec<&str> = code.variables().iter().map(|held| held.0).collect();
    assert_eq!(names, ["hits", "spot", "ready", "ratio"]);
    let fresh = || -> Result<CompiledTree, Box<dyn Error>> {
        let bound = Compiled::bind(*code, &table()?)?;
        Ok(Instance::with_scope(
            bound,
            Board::default(),
            0,
            GasScope::default(),
        ))
    };
    let mut counter = fresh()?;
    let (idle, count, full, seek) = (StateId(1), StateId(2), StateId(3), StateId(4));
    counter.start(&mut actor(&mut world, owner))?;
    for _ in 0..2 {
        assert_eq!(counter.active().last(), Some(&idle), "not full yet");
        counter.post(EventId(0))?;
        counter.tick(0.1, &mut actor(&mut world, owner))?;
        assert_eq!(counter.active().last(), Some(&count));
        counter.tick(0.1, &mut actor(&mut world, owner))?;
    }
    counter.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(counter.active().last(), Some(&full), "two hits");
    let board = counter.memory();
    assert_eq!(board.value(0), Some(Value::Whole(2)));
    assert_eq!(board.value(1), None, "the query never ran");
    assert_eq!(board.value(2), Some(Value::Flag(true)));
    assert_eq!(board.value(3), Some(Value::Number(1.0)));
    let record = counter.save()?;
    let mut restored = fresh()?;
    restored.restore(&record, &mut actor(&mut world, owner))?;
    assert_eq!(restored.active().last(), Some(&full));
    assert_eq!(restored.memory().value(0), Some(Value::Whole(2)));
    assert_eq!(restored.memory().value(3), Some(Value::Number(1.0)));
    assert_eq!(code.duty(seek, 0), Some(Duty::Query("Flank", Some(1))));
    Ok(())
}

#[test]
fn written_choices_take_the_highest_score_or_draw_by_weight() -> Outcome {
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: table()?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    let code = written::TREES
        .iter()
        .find(|code| code.name() == "Chooser")
        .ok_or("no chooser")?;
    let bound = Compiled::bind(*code, &table()?)?;
    let mut chooser: CompiledTree =
        Instance::with_scope(bound, Board::default(), 7, GasScope::default());
    let (best, draw, back) = (EventId(0), EventId(1), EventId(2));
    let (calm, angry) = (StateId(3), StateId(4));
    let (often, never, rare) = (StateId(6), StateId(7), StateId(8));
    chooser.start(&mut actor(&mut world, owner))?;
    let mut go = |chooser: &mut CompiledTree, event| -> Result<Option<StateId>, Box<dyn Error>> {
        chooser.post(event)?;
        chooser.tick(0.1, &mut actor(&mut world, owner))?;
        Ok(chooser.active().last().copied())
    };
    assert_eq!(go(&mut chooser, best)?, Some(calm), "calm starts higher");
    for (anger, expected) in [(2.0, angry), (1.0, calm)] {
        go(&mut chooser, back)?;
        assert!(chooser.memory_mut().put(1, Value::Number(anger)));
        assert_eq!(
            go(&mut chooser, best)?,
            Some(expected),
            "a tie keeps the first"
        );
    }
    go(&mut chooser, back)?;
    let mut drawn = [0u32; 3];
    for _ in 0..200 {
        let leaf = go(&mut chooser, draw)?.ok_or("no leaf")?;
        let at = [often, never, rare].iter().position(|held| *held == leaf);
        let count = drawn.get_mut(at.ok_or("not a move")?).ok_or("no move")?;
        *count += 1;
        go(&mut chooser, back)?;
    }
    let [often, never, rare] = drawn;
    assert_eq!(never, 0, "nothing weighs nothing");
    assert!(rare > 20 && often > 2 * rare, "three to one: {drawn:?}");
    Ok(())
}

#[test]
fn a_linked_tree_runs_in_place_counts_into_ours_and_starts_its_own_over() -> Outcome {
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: table()?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    let code = written::TREES
        .iter()
        .find(|code| code.name() == "Caller")
        .ok_or("no caller")?;
    let bound = Compiled::bind(*code, &table()?)?;
    let mut caller: CompiledTree =
        Instance::with_scope(bound, Board::default(), 3, GasScope::default());
    let (idle, add) = (StateId(1), StateId(4));
    caller.start(&mut actor(&mut world, owner))?;
    assert_eq!(caller.active().last(), Some(&idle));
    for call in 1..=2 {
        caller.post(EventId(0))?;
        caller.tick(0.1, &mut actor(&mut world, owner))?;
        assert_eq!(caller.active().last(), Some(&add));
        assert_eq!(caller.memory().value(0), Some(Value::Whole(call)));
        assert_eq!(caller.memory().value(1), Some(Value::Whole(6)), "its own");
        // The linked tree is done: its result is that of the state running it.
        caller.tick(0.1, &mut actor(&mut world, owner))?;
        assert_eq!(caller.active().last(), Some(&idle));
    }
    Ok(())
}

#[test]
fn a_tree_is_chosen_into_with_the_values_it_starts_over_with() -> Outcome {
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: table()?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    let code = written::TREES
        .iter()
        .find(|code| code.name() == "Squad")
        .ok_or("no squad")?;
    let fresh = || -> Result<CompiledTree, Box<dyn Error>> {
        let bound = Compiled::bind(*code, &table()?)?;
        let scope = GasScope::default();
        Ok(Instance::with_scope(bound, Board::default(), 3, scope))
    };
    let mut squad = fresh()?;
    let (reload, restart, again) = (EventId(0), EventId(1), EventId(2));
    let (fire, rest) = (StateId(5), StateId(6));
    let (ammo, eager) = (0, 1);
    squad.start(&mut actor(&mut world, owner))?;
    assert_eq!(squad.active().last(), Some(&fire));
    squad.tick(0.1, &mut actor(&mut world, owner))?;
    let spent = |squad: &CompiledTree| {
        let board = squad.memory();
        (board.value(ammo), board.value(eager))
    };
    let none = (Some(Value::Whole(0)), Some(Value::Whole(0)));
    assert_eq!(spent(&squad), none);
    // What stays active keeps its values, also once saved and restored.
    let record = squad.save()?;
    let mut squad = fresh()?;
    squad.restore(&record, &mut actor(&mut world, owner))?;
    squad.post(again)?;
    squad.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(squad.active().last(), Some(&fire));
    assert_eq!(spent(&squad), none, "nothing started over");
    // The volley starts over; the load is of the shooter, which stays.
    squad.post(restart)?;
    squad.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(squad.active().last(), Some(&rest));
    // Both start over, so the choice into them sees a load and the eagerness.
    squad.post(reload)?;
    let mut ticked = None;
    let counted = allocation_counter::measure(|| {
        ticked = Some(squad.tick(0.1, &mut actor(&mut world, owner)));
    });
    ticked.ok_or("no tick")??;
    assert_eq!(squad.active().last(), Some(&fire));
    assert_eq!(spent(&squad), none, "spent again");
    assert_eq!(counted.count_total, 0);
    Ok(())
}

#[derive(Debug)]
struct Plain;

impl AttributeRules for Plain {}

/// An entity with health of `left` out of 100 and a rage of 7.
fn hurt(world: &mut World, left: f64) -> Result<EntityId, &'static str> {
    let declared = |id, base| AttributeDeclaration {
        id: AttributeId::new(id),
        base,
        meta: false,
    };
    let set = SetDefinition {
        name: SetId::new(1),
        attributes: vec![declared(0, left), declared(1, 100.0), declared(2, 7.0)],
        rules: Rc::new(Plain),
    };
    let setup = EntitySetup {
        sets: vec![set.into()],
        ..EntitySetup::default()
    };
    world.spawn(&setup).map_err(|_| "spawn")
}

#[test]
fn a_tree_reads_values_of_the_game_and_never_takes_a_missing_one_as_zero() -> Outcome {
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: table()?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let code = written::TREES
        .iter()
        .find(|code| code.name() == "Triage")
        .ok_or("no triage")?;
    let strong = hurt(&mut world, 80.0)?;
    let weak = hurt(&mut world, 30.0)?;
    let bare = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    let table = table()?;
    for (owner, leaf) in [(strong, 1), (weak, 2), (bare, 2)] {
        let bound = Compiled::bind(*code, &table)?;
        let mut tree: CompiledTree =
            Instance::with_scope(bound, Board::default(), 0, GasScope::default());
        tree.start(&mut actor(&mut world, owner))?;
        assert_eq!(tree.active().last(), Some(&StateId(leaf)));
    }
    let bound = Compiled::bind(*code, &table)?;
    let board = Board::default();
    let read = |at, world: &mut World, owner| bound.number(at, &mut actor(world, owner), &board);
    assert_eq!(read(0, &mut world, strong), 0.8);
    assert_eq!(read(1, &mut world, strong), 7.0);
    assert!(read(0, &mut world, bare).is_nan(), "no health to divide");
    assert!(read(2, &mut world, strong).is_nan(), "no bag to count in");
    Ok(())
}

#[test]
fn a_state_asks_for_all_any_or_none_of_several_tags() -> Outcome {
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: table()?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let table = table()?;
    let code = written::TREES.iter().find(|code| code.name() == "Nerves");
    let code = code.ok_or("no nerves")?;
    for (tags, leaf) in [
        (&["Is.Armed", "Is.Scared"][..], 1),
        (&["Is.Armed"][..], 2),
        (&["Is.Scared"][..], 3),
        (&["Is.Hurt"][..], 3),
    ] {
        let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
        for name in tags {
            let tag = table.find(name).ok_or("no tag")?;
            world.add_tag(owner, tag);
        }
        let bound = Compiled::bind(*code, &table)?;
        let mut tree: CompiledTree =
            Instance::with_scope(bound, Board::default(), 0, GasScope::default());
        tree.start(&mut actor(&mut world, owner))?;
        assert_eq!(tree.active().last(), Some(&StateId(leaf)), "{tags:?}");
    }
    Ok(())
}

#[test]
fn an_actor_the_game_names_is_aimed_at_and_is_not_kept_by_a_save() -> Outcome {
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: table()?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let table = table()?;
    let code = written::TREES.iter().find(|code| code.name() == "Hunt");
    let code = code.ok_or("no hunt")?;
    let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    let prey = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    let bound = Compiled::bind(*code, &table)?;
    let mut tree: CompiledTree =
        Instance::with_scope(bound.clone(), Board::default(), 0, GasScope::default());
    tree.start(&mut actor(&mut world, owner))?;
    assert_eq!(tree.active().last(), Some(&StateId(2)), "no prey yet");

    assert!(tree.memory_mut().put(0, Value::Actor(Some(prey))));
    tree.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(tree.active().last(), Some(&StateId(1)));
    let asked: Vec<_> = tree.memory_mut().news().collect();
    assert_eq!(asked, [(StateId(1), 0, None)]);
    let aim = Duty::Aim {
        ability: 0,
        event: 0,
        target: 0,
    };
    assert_eq!(code.duty(StateId(1), 0), Some(aim));

    let record = tree.save()?;
    let mut back: CompiledTree =
        Instance::with_scope(bound.clone(), Board::default(), 0, GasScope::default());
    back.restore(&record, &mut actor(&mut world, owner))?;
    assert_eq!(back.memory().value(0), None, "the game names it again");

    let named = tree.memory().value(0);
    assert_eq!(named, Some(Value::Actor(Some(prey))));
    let read = |world: &mut World| bound.number(0, &mut actor(world, owner), tree.memory());
    assert_eq!(read(&mut world), 1.0);
    world.dispose(prey).map_err(|_| "dispose")?;
    assert!(read(&mut world).is_nan(), "gone is not the same as none");
    Ok(())
}

#[test]
fn the_written_warden_asks_nested_tags_and_holds_its_effect() -> Outcome {
    let built = || -> Result<TagTable, &'static str> {
        let mut declared = TagDeclarations::default();
        written::state_tags(&mut declared).ok_or("the tags")?;
        written::tags(&mut declared).ok_or("the tags of the game")?;
        TagTable::build(&declared).map_err(|_| "the table")
    };
    let table = built()?;
    let mut library = Library::default();
    written::declare(&mut library, &table).ok_or("the effects")?;
    let effects = |name: &str| library.find_effect(name).cloned();
    let code = written::TREES
        .iter()
        .find(|code| code.name() == "Warden")
        .ok_or("no warden")?;
    let unheld = Compiled::bind(*code, &table).map(|_| ());
    assert_eq!(unheld, Err(BindError::Effect("Ward")));
    let passing = |_: &str| Some(Rc::new(EffectDefinition::new(DurationPolicy::Instant)));
    let refused = Compiled::bind_with(*code, &table, &passing).map(|_| ());
    assert_eq!(refused, Err(BindError::Unsupported("Ward")));

    let warded = table.find("State.Warded").ok_or("no tag")?;
    let asked = |held: &[&str]| -> Result<StateId, Box<dyn Error>> {
        let mut world = World::new(WorldConfig {
            limits: Limits::default(),
            table: built()?,
            random: Box::new(Quiet),
        })
        .map_err(|_| "the world")?;
        let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
        for name in held {
            world.add_tag(owner, table.find(name).ok_or("no tag")?);
        }
        let bound = Compiled::bind_with(*code, &table, &effects)?;
        let mut run: CompiledTree =
            Instance::with_scope(bound, Board::default(), 0, GasScope::default());
        run.start(&mut actor(&mut world, owner))?;
        let leaf = run.active().last().copied().ok_or("not running")?;
        let holds = |world: &World| world.tags(owner).map(|tags| tags.count_exact(warded));
        assert_eq!(
            holds(&world),
            Some(u32::from(leaf == StateId(1))),
            "{held:?}"
        );
        run.stop(&mut actor(&mut world, owner));
        assert_eq!(holds(&world), Some(0), "left with the state");
        assert_eq!(world.effects(owner).len(), 0);
        Ok(leaf)
    };
    // Ward: armed, and hurt or not scared. Hide: not both armed and scared.
    assert_eq!(asked(&["Is.Armed"])?, StateId(1));
    assert_eq!(asked(&["Is.Armed", "Is.Scared", "Is.Hurt"])?, StateId(1));
    assert_eq!(asked(&["Is.Armed", "Is.Scared"])?, StateId(3));
    assert_eq!(asked(&["Is.Scared"])?, StateId(2));
    Ok(())
}

#[test]
fn a_written_tree_says_what_it_reads_of_its_actor() -> Outcome {
    let read = |name: &str| {
        let found = written::TREES.iter().find(|code| code.name() == name);
        found.map(|code| Reads::of(*code)).ok_or("no such tree")
    };
    let neither = Reads::default();
    assert_eq!(read("Guard")?, neither);
    let items = Reads {
        items: true,
        ..neither
    };
    // By a condition of a state.
    assert_eq!(read("Chest")?, items);
    // By a variable that counts an item.
    let counted = written::TREES
        .iter()
        .filter(|code| {
            let mut derived = code.derived().iter();
            derived.any(|held| matches!(held.1, Derived::Items(_)))
        })
        .map(|code| Reads::of(*code).items);
    assert_eq!(counted.collect::<Vec<_>>(), [true]);
    let quests = written::TREES
        .iter()
        .filter(|code| Reads::of(**code).quests);
    assert!(quests.count() > 0);
    Ok(())
}

/// As Unreal does: a rule that jumps into a group asks for what the group
/// asks, whether the group is entered by it or holds the actor already.
#[test]
fn a_rule_into_a_group_asks_for_what_the_group_asks() -> Outcome {
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: table()?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    let invited = table()?.find("Is.Invited").ok_or("no tag")?;
    let code = written::TREES.iter().find(|code| code.name() == "Gate");
    let bound = Compiled::bind(*code.ok_or("no gate")?, &table()?)?;
    let mut gate: CompiledTree =
        Instance::with_scope(bound, Board::default(), 0, GasScope::default());
    let leaf = |gate: &CompiledTree| gate.active().last().copied();
    let (step, knock) = (EventId(0), EventId(1));
    let (outside, porch, hall) = (Some(StateId(1)), Some(StateId(3)), Some(StateId(4)));
    gate.start(&mut actor(&mut world, owner))?;
    assert_eq!(leaf(&gate), outside);

    gate.post(step)?;
    let report = gate.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(report.unhandled, Some(step), "not invited");
    assert_eq!(leaf(&gate), outside);

    world.add_tag(owner, invited);
    gate.post(knock)?;
    gate.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(leaf(&gate), porch);

    world.remove_tag(owner, invited);
    gate.post(step)?;
    let report = gate.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(report.unhandled, Some(step), "no longer invited");
    assert_eq!(leaf(&gate), porch, "nobody is put out");

    world.add_tag(owner, invited);
    gate.post(step)?;
    gate.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(leaf(&gate), hall);
    Ok(())
}

/// A tree run by a state asks its own states only: the caller holds the actor
/// already.
#[test]
fn a_rule_of_a_tree_that_is_run_does_not_ask_the_caller_again() -> Outcome {
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: table()?,
        random: Box::new(Quiet),
    })
    .map_err(|_| "the world")?;
    let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
    let tag = |name: &str| table()?.find(name).ok_or("no tag");
    let (dressed, invited) = (tag("Is.Dressed")?, tag("Is.Invited")?);
    let code = written::TREES.iter().find(|code| code.name() == "Party");
    let bound = Compiled::bind(*code.ok_or("no party")?, &table()?)?;
    let mut party: CompiledTree =
        Instance::with_scope(bound, Board::default(), 0, GasScope::default());
    let leaf = |party: &CompiledTree| party.active().last().copied();
    let (step, knock) = (EventId(0), EventId(1));
    world.add_tag(owner, dressed);
    party.start(&mut actor(&mut world, owner))?;
    assert_eq!(leaf(&party), Some(StateId(3)), "outside");

    world.add_tag(owner, invited);
    party.post(knock)?;
    party.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(leaf(&party), Some(StateId(5)), "porch");

    world.remove_tag(owner, dressed);
    party.post(step)?;
    party.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(leaf(&party), Some(StateId(6)), "hall");

    // Its root is entered again without asking the state that runs it.
    party.post(EventId(2))?;
    party.tick(0.1, &mut actor(&mut world, owner))?;
    assert_eq!(leaf(&party), Some(StateId(3)), "outside again");
    Ok(())
}
