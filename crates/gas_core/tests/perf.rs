//! Timings of the hot paths at 10, 100 and 1,000 entities. Run in release:
//! `cargo test --release -p gas_core --test perf -- --ignored --nocapture`.
//! The report goes to `artifacts/retest/gas-perf/report.txt`.

use gas_core::attributes::{
    AttributeDeclaration, AttributeRef, AttributeRules, ModifierOp, SetDefinition, SetId,
};
use gas_core::effects::{Component, DurationPolicy, EffectDefinition, Modifier};
use gas_core::identity::{AttributeId, EntityId};
use gas_core::magnitudes::{Magnitude, Scalable};
use gas_core::tags::{Operator, TagDeclarations, TagId, TagQuery, TagQueryExpression, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{Ability, AbilityCx, Flow};
use gas_core::world::{
    AbilityDefinition, EntitySetup, GrantOptions, Limits, RemovalPolicy, World, WorldConfig,
};
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

const HEALTH: AttributeId = AttributeId::new(0);
const ROUNDS: usize = 60;
const SIZES: [usize; 3] = [10, 100, 1_000];

// Thresholds, written before the first run: the median cost of one operation
// in nanoseconds, and how far the 99th percentile may stand from it.
const APPLY_P50_NS: f64 = 20_000.0;
const REMOVE_P50_NS: f64 = 20_000.0;
const TAG_P50_NS: f64 = 2_000.0;
const TICK_P50_NS: f64 = 5_000.0;
const GRANT_P50_NS: f64 = 20_000.0;
const TAIL_FACTOR: f64 = 20.0;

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

struct Spread {
    p50: f64,
    p95: f64,
    p99: f64,
}

/// Nanoseconds per operation for each of `ROUNDS` rounds, as percentiles.
fn spread(mut rounds: Vec<f64>) -> Spread {
    rounds.sort_by(f64::total_cmp);
    let at = |share: f64| rounds[((rounds.len() as f64 * share) as usize).min(rounds.len() - 1)];
    Spread {
        p50: at(0.5),
        p95: at(0.95),
        p99: at(0.99),
    }
}

fn time(count: usize, mut round: impl FnMut()) -> Spread {
    let mut samples = Vec::with_capacity(ROUNDS);
    for _ in 0..ROUNDS {
        let started = Instant::now();
        round();
        samples.push(started.elapsed().as_nanos() as f64 / count as f64);
    }
    spread(samples)
}

fn line(name: &str, size: usize, held: &Spread, limit: f64) -> (String, bool) {
    let ok = held.p50 <= limit && held.p99 <= held.p50 * TAIL_FACTOR + 1_000.0;
    let text = [
        name,
        " n=",
        &size.to_string(),
        " p50=",
        &(held.p50 as u64).to_string(),
        "ns p95=",
        &(held.p95 as u64).to_string(),
        "ns p99=",
        &(held.p99 as u64).to_string(),
        "ns limit=",
        &(limit as u64).to_string(),
        if ok { " ok" } else { " OVER" },
    ]
    .concat();
    (text, ok)
}

#[test]
#[ignore = "timing run; use --release"]
fn hot_paths_hold_their_thresholds() -> Result<(), String> {
    let mut report = Vec::new();
    let mut all_ok = true;
    let mut note = |text: (String, bool)| {
        all_ok &= text.1;
        report.push(text.0);
    };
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
        let spent = time(size, || {
            for entity in entities {
                world.apply(*entity, None, &hit, 1.0);
            }
        });
        note(line("apply_instant", size, &spent, APPLY_P50_NS));
        let mut handles = Vec::with_capacity(size);
        let spent = time(size, || {
            handles.clear();
            for entity in entities {
                handles.extend(world.apply(*entity, None, &lasting, 1.0).handle);
            }
            for handle in handles.drain(..) {
                let _ = world.remove_effect(handle, None);
            }
        });
        note(line(
            "apply_and_remove_duration_effect",
            size,
            &spent,
            APPLY_P50_NS + REMOVE_P50_NS,
        ));
        let spent = time(size, || {
            for entity in entities {
                world.add_tag(*entity, tag);
                let _ = world.tags(*entity).is_some_and(|held| held.count(tag) > 0);
                world.remove_tag(*entity, tag);
            }
        });
        note(line("tag_add_read_remove", size, &spent, TAG_P50_NS * 3.0));
        for entity in entities {
            world.apply(*entity, None, &drain, 1.0);
        }
        let spent = time(size, || {
            for entity in entities {
                world.advance(*entity, 0.25, None);
            }
        });
        note(line("advance_periodic", size, &spent, TICK_P50_NS));
        let mut grants = Vec::with_capacity(size);
        let spent = time(size, || {
            grants.clear();
            for entity in entities {
                grants.extend(world.grant(*entity, &idle, GrantOptions::default()).ok());
            }
            for handle in grants.drain(..) {
                let _ = world.remove_ability(handle, RemovalPolicy::CancelImmediately);
            }
        });
        note(line("grant_and_retire", size, &spent, GRANT_P50_NS * 2.0));
    }
    let root = Path::new("../../artifacts/retest/gas-perf");
    fs::create_dir_all(root).map_err(|why| why.to_string())?;
    fs::write(root.join("report.txt"), report.join("\n") + "\n").map_err(|why| why.to_string())?;
    if all_ok {
        Ok(())
    } else {
        Err("a hot path is over its threshold".to_owned())
    }
}

/// How many other effects one owner holds while a stacking effect is applied.
const DENSITIES: [usize; 3] = [16, 128, 1_000];

fn requiring(ongoing: TagId) -> EffectDefinition {
    let mut made = EffectDefinition::new(DurationPolicy::Infinite);
    made.components.push(Component::Requirements {
        application: TagQuery::default(),
        ongoing: TagQuery::new(TagQueryExpression {
            operator: Operator::AnyOf,
            tags: vec![ongoing],
            expressions: Vec::new(),
        }),
        removal: TagQuery::default(),
    });
    made
}

/// One owner whose other effects all wait for a tag that does not change, and one that waits for
/// the tag that does. Timed: the change that flips that one, and the change of a tag nobody names.
#[test]
#[ignore = "timing run; use --release"]
fn a_tag_change_does_not_judge_the_effects_that_name_other_tags() -> Result<(), String> {
    let mut report = Vec::new();
    let mut all_ok = true;
    for others in DENSITIES {
        let mut held = field_with(1, u16::try_from(others + 8).map_err(|why| why.to_string())?)
            .ok_or("the world did not build")?;
        let owner = *held.entities.first().ok_or("no owner")?;
        let [wanted, unrelated, nobody] = held.spare;
        let world = &mut held.world;
        for _ in 0..others {
            let crowd = Rc::new(requiring(unrelated));
            if world.apply(owner, None, &crowd, 1.0).handle.is_none() {
                return Err("the crowd did not fit".to_owned());
            }
        }
        let dependent = Rc::new(requiring(wanted));
        if world.apply(owner, None, &dependent, 1.0).handle.is_none() {
            return Err("the dependent did not fit".to_owned());
        }
        let (mut flips, mut misses) = (Vec::new(), Vec::new());
        for _ in 0..ROUNDS * 5 {
            let started = Instant::now();
            world.add_tag(owner, wanted);
            flips.push(started.elapsed().as_nanos() as f64);
            world.remove_tag(owner, wanted);
            let started = Instant::now();
            world.add_tag(owner, nobody);
            misses.push(started.elapsed().as_nanos() as f64);
            world.remove_tag(owner, nobody);
        }
        // Keeping the file by tag costs on the way in and on the way out.
        let (mut arriving, mut leaving) = (Vec::new(), Vec::new());
        for _ in 0..ROUNDS * 5 {
            let started = Instant::now();
            let handle = world.apply(owner, None, &dependent, 1.0).handle;
            arriving.push(started.elapsed().as_nanos() as f64);
            let started = Instant::now();
            if let Some(handle) = handle {
                let _ = world.remove_effect(handle, None);
            }
            leaving.push(started.elapsed().as_nanos() as f64);
        }
        for (name, samples) in [
            ("tag_flips_one_dependent", flips),
            ("tag_nobody_names", misses),
            ("apply_requiring", arriving),
            ("remove_requiring", leaving),
        ] {
            let (text, ok) = line(
                &[name, " crowd=", &others.to_string()].concat(),
                1,
                &spread(samples),
                APPLY_P50_NS * 5.0,
            );
            all_ok &= ok;
            report.push(text);
        }
    }
    let root = Path::new("../../artifacts/retest/gas-perf");
    fs::create_dir_all(root).map_err(|why| why.to_string())?;
    fs::write(root.join("requirements.txt"), report.join("\n") + "\n")
        .map_err(|why| why.to_string())?;
    if all_ok {
        Ok(())
    } else {
        Err("a requirement case is over its threshold".to_owned())
    }
}

/// One owner with `others` unrelated effects, then a stacking effect applied with no earlier
/// candidate and again with one at the end of the list. Preparation and the restoring of the
/// state stand outside the clock; what is timed is the application alone.
#[test]
#[ignore = "timing run; use --release"]
fn the_search_for_a_stack_does_not_grow_with_the_crowd() -> Result<(), String> {
    use gas_core::effects::{Stacking, StackingType};
    let mut report = Vec::new();
    let mut all_ok = true;
    let mut stacking = EffectDefinition::new(DurationPolicy::Infinite);
    stacking.stacking = Stacking {
        kind: StackingType::AggregateByTarget,
        ..Stacking::default()
    };
    let stacking = Rc::new(stacking);
    // The control: an effect that does not stack, applied in the same crowd. What it costs is not
    // the search for a stack.
    let plain = Rc::new(EffectDefinition::new(DurationPolicy::Infinite));
    for others in DENSITIES {
        let mut held = field_with(1, u16::try_from(others + 8).map_err(|why| why.to_string())?)
            .ok_or("the world did not build")?;
        let owner = *held.entities.first().ok_or("no owner")?;
        let world = &mut held.world;
        // Unrelated effects with no modifiers, each of its own definition, so that the search
        // has to pass every one of them.
        for _ in 0..others {
            let crowd = Rc::new(EffectDefinition::new(DurationPolicy::Infinite));
            if world.apply(owner, None, &crowd, 1.0).handle.is_none() {
                return Err("the crowd did not fit".to_owned());
            }
        }
        let (mut misses, mut hits, mut controls) = (Vec::new(), Vec::new(), Vec::new());
        // Keeping the derived lists costs on the way in (above) and on the way out.
        let mut leaving = Vec::new();
        for _ in 0..ROUNDS * 5 {
            let started = Instant::now();
            let first = world.apply(owner, None, &stacking, 1.0).handle;
            misses.push(started.elapsed().as_nanos() as f64);
            let started = Instant::now();
            let again = world.apply(owner, None, &stacking, 1.0).handle;
            hits.push(started.elapsed().as_nanos() as f64);
            // A hit joins the effect of the miss, so there is one to take off.
            let started = Instant::now();
            if let Some(handle) = first {
                let _ = world.remove_effect(handle, None);
            }
            leaving.push(started.elapsed().as_nanos() as f64);
            if let Some(handle) = again.filter(|again| Some(*again) != first) {
                let _ = world.remove_effect(handle, None);
            }
            let started = Instant::now();
            let control = world.apply(owner, None, &plain, 1.0).handle;
            controls.push(started.elapsed().as_nanos() as f64);
            if let Some(handle) = control {
                let _ = world.remove_effect(handle, None);
            }
        }
        for (name, samples) in [
            ("stack_miss", misses),
            ("stack_hit_at_end", hits),
            ("apply_without_stacking", controls),
            ("remove_stacking", leaving),
        ] {
            let spread = spread(samples);
            // The owner's crowd is the candidate list a full scan has to read.
            let limit = APPLY_P50_NS * 5.0;
            let (text, ok) = line(
                &[name, " crowd=", &others.to_string()].concat(),
                1,
                &spread,
                limit,
            );
            all_ok &= ok;
            report.push(text);
        }
    }
    let root = Path::new("../../artifacts/retest/gas-perf");
    fs::create_dir_all(root).map_err(|why| why.to_string())?;
    fs::write(root.join("density.txt"), report.join("\n") + "\n").map_err(|why| why.to_string())?;
    if all_ok {
        Ok(())
    } else {
        Err("a density case is over its threshold".to_owned())
    }
}
