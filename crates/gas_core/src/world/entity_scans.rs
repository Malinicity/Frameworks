//! What finding the last handle and counting the modifiers held cost, neither of which walks the
//! effect list, beside a whole application and removal among the same effects. Run in release with
//! nothing else running: `cargo test --release -p gas_core --lib scans -- --ignored`.

use super::super::{EntitySetup, Limits, World, WorldConfig};
use crate::effects::{DurationPolicy, EffectDefinition};
use crate::tags::{TagDeclarations, TagTable};
use crate::values::RandomSource;
use std::hint::black_box;
use std::rc::Rc;
use std::time::Instant;

const DENSITIES: [u16; 3] = [16, 128, 1_000];
const OBSERVATIONS: usize = 300;
/// One lookup is too short for one reading of the clock.
const PER_SAMPLE: u32 = 1_000;

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

#[derive(Debug)]
struct Unbuilt;

/// The nanoseconds of each sample of `operations` calls of `walk`, in the order taken.
fn time(operations: u32, mut walk: impl FnMut()) -> Vec<u128> {
    (0..OBSERVATIONS)
        .map(|_| {
            let started = Instant::now();
            for _ in 0..operations {
                walk();
            }
            started.elapsed().as_nanos()
        })
        .collect()
}

#[test]
#[ignore = "timing run; use --release"]
fn scans_of_the_effect_list_are_timed_apart() -> Result<(), Unbuilt> {
    let mut report = Vec::new();
    let mut samples = vec!["case\tcrowd\toperations_per_sample\tnanoseconds".to_owned()];
    let plain = Rc::new(EffectDefinition::new(DurationPolicy::Infinite));
    for others in DENSITIES {
        let mut world = World::new(WorldConfig {
            limits: Limits {
                effects: others + 8,
                ..Limits::default()
            },
            table: TagTable::build(&TagDeclarations::default()).map_err(|_| Unbuilt)?,
            random: Box::new(Still),
        })
        .map_err(|_| Unbuilt)?;
        let actor = world.spawn(&EntitySetup::default()).map_err(|_| Unbuilt)?;
        let mut last = None;
        for _ in 0..others {
            last = world.apply(actor, None, &plain, 1.0).handle;
        }
        let last = last.ok_or(Unbuilt)?;
        let held = world.entity(actor).ok_or(Unbuilt)?;
        if held.effects.len() != usize::from(others)
            || held.position(last) != Some(usize::from(others) - 1)
        {
            return Err(Unbuilt);
        }
        let position = time(PER_SAMPLE, || {
            black_box(black_box(held).position(black_box(last)));
        });
        let modifiers = time(PER_SAMPLE, || {
            black_box(black_box(held).modifiers_held());
        });
        let mut worked = true;
        let whole = time(1, || {
            let applied = world.apply(actor, None, &plain, 1.0).handle;
            worked &= applied.is_some_and(|one| world.remove_effect(one, None).is_ok());
        });
        if !worked {
            return Err(Unbuilt);
        }
        for (name, operations, taken) in [
            ("position_of_the_last", PER_SAMPLE, position),
            ("modifiers_held", PER_SAMPLE, modifiers),
            ("apply_and_remove", 1, whole),
        ] {
            let mut ordered = taken.clone();
            ordered.sort_unstable();
            // Nearest rank of 50 and 95 in the fixed number of observations.
            let at = |percent: usize| {
                let rank = (ordered.len() * percent).div_ceil(100);
                ordered
                    .get(rank.saturating_sub(1))
                    .map(|&nanos| nanos as f64 / f64::from(operations))
                    .ok_or(Unbuilt)
            };
            report.push(
                [
                    name,
                    " crowd=",
                    &others.to_string(),
                    " observations=",
                    &taken.len().to_string(),
                    " operations_per_sample=",
                    &operations.to_string(),
                    " p50=",
                    &at(50)?.to_string(),
                    "ns p95=",
                    &at(95)?.to_string(),
                    "ns",
                ]
                .concat(),
            );
            let taken: Vec<String> = taken.iter().map(u128::to_string).collect();
            samples.push(
                [
                    name,
                    &others.to_string(),
                    &operations.to_string(),
                    &taken.join(" "),
                ]
                .join("\t"),
            );
        }
    }
    let root = std::path::Path::new("../../artifacts/retest/gas-perf");
    std::fs::create_dir_all(root).map_err(|_| Unbuilt)?;
    std::fs::write(root.join("scans.txt"), report.join("\n") + "\n").map_err(|_| Unbuilt)?;
    std::fs::write(root.join("scans-samples.tsv"), samples.join("\n") + "\n").map_err(|_| Unbuilt)
}
