//! Timings of the hot paths at 10, 100 and 1,000 entities, and of one owner among many effects.
//! Run in release with nothing else running:
//! `cargo test --release -p gas_core --test perf -- --ignored --nocapture`.
//! Reports and raw samples go to `artifacts/retest/gas-perf/`. Every round checks, off the clock,
//! that what it timed did its work.

#[path = "perf/crowd.rs"]
mod crowd;
#[path = "perf/report.rs"]
mod report;

use gas_core::attributes::{
    AttributeDeclaration, AttributeRef, AttributeRules, ModifierOp, SetDefinition, SetId,
};
use gas_core::effects::{ApplicationResult, DurationPolicy, EffectDefinition, Modifier};
use gas_core::identity::{AttributeId, EntityId};
use gas_core::magnitudes::{Magnitude, Scalable};
use gas_core::tags::{TagDeclarations, TagId, TagQuery, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{Ability, AbilityCx, Flow};
use gas_core::world::{
    AbilityDefinition, EntitySetup, GrantOptions, Limits, RemovalPolicy, World, WorldConfig,
};
use report::{Case, ROUNDS, Report};
use std::rc::Rc;
use std::time::Instant;

const HEALTH: AttributeId = AttributeId::new(0);
const SIZES: [usize; 3] = [10, 100, 1_000];

// Thresholds, written before the first run: the median cost of one operation in nanoseconds.
const APPLY_P50_NS: f64 = 20_000.0;
const REMOVE_P50_NS: f64 = 20_000.0;
const TAG_P50_NS: f64 = 2_000.0;
const TICK_P50_NS: f64 = 5_000.0;
const GRANT_P50_NS: f64 = 20_000.0;

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

#[derive(Debug)]
struct Plain;

impl AttributeRules for Plain {}

struct Idle;

impl Ability for Idle {
    fn activate(&self, _: &mut AbilityCx<'_>) -> Flow {
        Flow::Returned
    }
}

fn modifier(amount: f64) -> Modifier {
    Modifier {
        attribute: AttributeRef {
            set: None,
            attribute: HEALTH,
        },
        operation: ModifierOp::Add,
        magnitude: Magnitude::Scalable(Scalable::flat(amount)),
        channel: 0,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }
}

struct Field {
    world: World,
    entities: Vec<EntityId>,
    tag: TagId,
    /// Three more tags that start on no entity.
    spare: [TagId; 3],
}

fn field(count: usize) -> Option<Field> {
    field_with(count, Limits::default().effects)
}

fn field_with(count: usize, room: u16) -> Option<Field> {
    let mut tags = TagDeclarations::default();
    tags.add("State.Burning").ok()?;
    for name in ["State.Wanted", "State.Unrelated", "State.Unnamed"] {
        tags.add(name).ok()?;
    }
    let table = TagTable::build(&tags).ok()?;
    let tag = table.find("State.Burning")?;
    let spare = [
        table.find("State.Wanted")?,
        table.find("State.Unrelated")?,
        table.find("State.Unnamed")?,
    ];
    let limits = Limits {
        entities: u32::try_from(count).ok()?,
        effects: room,
        ..Limits::default()
    };
    let mut world = World::new(WorldConfig {
        limits,
        table,
        random: Box::new(Still),
    })
    .ok()?;
    let set = SetDefinition {
        name: SetId::new(0),
        attributes: vec![AttributeDeclaration {
            id: HEALTH,
            base: 1_000.0,
            meta: false,
        }],
        rules: Rc::new(Plain),
    };
    let mut entities = Vec::with_capacity(count);
    for _ in 0..count {
        let setup = EntitySetup {
            sets: vec![set.clone().into()],
            ..EntitySetup::default()
        };
        entities.push(world.spawn(&setup).ok()?);
    }
    Some(Field {
        world,
        entities,
        tag,
        spare,
    })
}

/// The nanoseconds of `ROUNDS` runs of `round`, which reads the clock itself, so that what it
/// checks afterwards is off it.
fn time(mut round: impl FnMut() -> Option<u128>) -> Result<Vec<u128>, String> {
    (0..ROUNDS)
        .map(|_| round().ok_or_else(|| "an operation did not do its work".to_owned()))
        .collect()
}

/// `held` when the operations timed did what they are for.
fn done(held: u128, worked: bool) -> Option<u128> {
    worked.then_some(held)
}

#[test]
#[ignore = "timing run; use --release"]
fn hot_paths_hold_their_thresholds() -> Result<(), String> {
    let mut report = Report::new();
    let mut hit = EffectDefinition::new(DurationPolicy::Instant);
    hit.modifiers = vec![modifier(-1.0)];
    let hit = Rc::new(hit);
    let mut lasting = EffectDefinition::new(DurationPolicy::Duration);
    lasting.duration = 60.0;
    lasting.modifiers = vec![modifier(1.0)];
    let lasting = Rc::new(lasting);
    let mut drain = EffectDefinition::new(DurationPolicy::Infinite);
    drain.period = 0.5;
    drain.modifiers = vec![modifier(-1.0)];
    let drain = Rc::new(drain);
    let idle = Rc::new(AbilityDefinition::new(Rc::new(|| {
        Some(Box::new(Idle) as Box<dyn Ability>)
    })));
    for size in SIZES {
        let mut held = field(size).ok_or("the world did not build")?;
        let (world, entities, tag) = (&mut held.world, &held.entities, held.tag);
        let mut note = |name, taken: &[u128], limit| {
            let case = Case {
                name,
                crowd: size,
                operations_per_sample: size,
                taken,
            };
            report.note(case, limit)
        };
        let empty = |world: &World| entities.iter().all(|one| world.effects(*one).is_empty());

        let mut applied: Vec<ApplicationResult> = Vec::with_capacity(size);
        let taken = time(|| {
            applied.clear();
            let started = Instant::now();
            for entity in entities {
                applied.push(world.apply(*entity, None, &hit, 1.0));
            }
            let spent = started.elapsed().as_nanos();
            done(spent, applied.iter().all(|one| one.is_ok()) && empty(world))
        })?;
        note("apply_instant", &taken, APPLY_P50_NS)?;

        let mut handles = Vec::with_capacity(size);
        let mut removed = Vec::with_capacity(size);
        let taken = time(|| {
            handles.clear();
            removed.clear();
            let started = Instant::now();
            for entity in entities {
                handles.extend(world.apply(*entity, None, &lasting, 1.0).handle);
            }
            for &handle in &handles {
                removed.push(world.remove_effect(handle, None).is_ok());
            }
            let spent = started.elapsed().as_nanos();
            let worked = handles.len() == size && removed.iter().all(|one| *one);
            done(spent, worked && empty(world))
        })?;
        note(
            "apply_and_remove_duration_effect",
            &taken,
            APPLY_P50_NS + REMOVE_P50_NS,
        )?;

        let mut seen = Vec::with_capacity(size);
        let taken = time(|| {
            seen.clear();
            let started = Instant::now();
            for entity in entities {
                world.add_tag(*entity, tag);
                seen.push(world.tags(*entity).is_some_and(|held| held.count(tag) > 0));
                world.remove_tag(*entity, tag);
            }
            let spent = started.elapsed().as_nanos();
            let left = |one: &EntityId| world.tags(*one).is_some_and(|held| held.count(tag) == 0);
            done(
                spent,
                seen.iter().all(|one| *one) && entities.iter().all(left),
            )
        })?;
        note("tag_add_read_remove", &taken, TAG_P50_NS * 3.0)?;

        for entity in entities {
            if world.apply(*entity, None, &drain, 1.0).handle.is_none() {
                return Err("a periodic effect did not apply".to_owned());
            }
        }
        let health = |world: &World, one: EntityId| {
            world.attributes(one).and_then(|set| set.current(HEALTH))
        };
        let before: Vec<_> = entities.iter().map(|one| health(world, *one)).collect();
        let taken = time(|| {
            let started = Instant::now();
            for entity in entities {
                world.advance(*entity, 0.25, None);
            }
            Some(started.elapsed().as_nanos())
        })?;
        let drained = entities.iter().zip(&before);
        if !drained
            .into_iter()
            .all(|(one, was)| health(world, *one) < *was)
        {
            return Err("a periodic effect did not tick".to_owned());
        }
        note("advance_periodic", &taken, TICK_P50_NS)?;

        let mut grants = Vec::with_capacity(size);
        // The first grant of a world makes the room for its answers: an admission cost,
        // paid once, that the warmed rounds must not carry.
        for entity in entities {
            let first = world.grant(*entity, &idle, GrantOptions::default()).ok();
            let removed =
                first.map(|held| world.remove_ability(held, RemovalPolicy::CancelImmediately));
            if !removed.is_some_and(|gone| gone.is_ok()) {
                return Err("an ability was not granted and retired".to_owned());
            }
        }
        let taken = time(|| {
            grants.clear();
            removed.clear();
            let started = Instant::now();
            for entity in entities {
                grants.extend(world.grant(*entity, &idle, GrantOptions::default()).ok());
            }
            for &handle in &grants {
                let gone = world.remove_ability(handle, RemovalPolicy::CancelImmediately);
                removed.push(gone.is_ok());
            }
            let spent = started.elapsed().as_nanos();
            let left = grants.iter().any(|handle| world.ability(*handle).is_some());
            let worked = grants.len() == size && removed.iter().all(|one| *one);
            done(spent, worked && !left)
        })?;
        note("grant_and_retire", &taken, GRANT_P50_NS * 2.0)?;
    }
    report.keep("report")
}
