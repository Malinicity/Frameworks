//! What one entity takes when it is spawned. Tooling shows a project the memory of its
//! capacities from the figures of `world::standard`, which this holds to the core.

use super::Still;
use allocation_counter::measure;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::world::{EntitySetup, Limits, World, WorldConfig, standard};

/// How far a figure may be from what a spawn takes, in parts of a hundred.
const SLACK: u64 = 5;

/// The bytes the world keeps after it spawns one entity with `limits`.
fn spawned(limits: Limits) -> Option<u64> {
    let table = TagTable::build(&TagDeclarations::default()).ok()?;
    let mut world = World::new(WorldConfig {
        limits,
        table,
        random: Box::new(Still),
    })
    .ok()?;
    let setup = EntitySetup::default();
    let mut made = false;
    let used = measure(|| made = world.spawn(&setup).is_ok());
    made.then(|| u64::try_from(used.bytes_current).ok())?
}

/// The figure for an entity of `limits`.
fn told(limits: &Limits) -> u64 {
    standard::ENTITY_BYTES
        + u64::from(limits.tags) * standard::TAG_BYTES
        + u64::from(limits.attributes) * standard::ATTRIBUTE_BYTES
        + u64::from(limits.modifiers) * standard::MODIFIER_BYTES
        + u64::from(limits.effects) * standard::EFFECT_BYTES
        + u64::from(limits.abilities) * standard::ABILITY_BYTES
}

/// The usual capacities, and each reserved one doubled by itself, so that a figure that
/// moved is named by the case that fails.
#[test]
fn a_spawned_entity_takes_what_the_figures_say() {
    let usual = Limits::default();
    let cases = [
        ("usual", usual),
        (
            "tags",
            Limits {
                tags: usual.tags * 2,
                ..usual
            },
        ),
        (
            "attributes",
            Limits {
                attributes: usual.attributes * 2,
                ..usual
            },
        ),
        (
            "modifiers",
            Limits {
                modifiers: usual.modifiers * 2,
                ..usual
            },
        ),
        (
            "effects",
            Limits {
                effects: usual.effects * 2,
                ..usual
            },
        ),
        (
            "abilities",
            Limits {
                abilities: usual.abilities * 2,
                ..usual
            },
        ),
    ];
    for (name, limits) in cases {
        let (held, said) = (spawned(limits), told(&limits));
        assert!(
            held.is_some_and(|held| held.abs_diff(said) * 100 <= said * SLACK),
            "{name}: a spawn keeps {held:?} bytes, the figures say {said}"
        );
    }
}
