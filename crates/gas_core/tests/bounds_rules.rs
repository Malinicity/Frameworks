//! What the compiler writes for the bounds of the `Attribute` table, run
//! against the core.

#[allow(dead_code)]
mod bounds {
    include!("../../compiler/tests/golden/bounds.rs");
}

use gas_core::library::Library;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{EntitySetup, Limits, World, WorldConfig};

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.5
    }
}

#[test]
fn bounds_keep_the_pools_in_range() -> Result<(), Box<dyn std::error::Error>> {
    let mut declarations = TagDeclarations::default();
    bounds::tags(&mut declarations).ok_or("tags")?;
    let table = TagTable::build(&declarations).ok().ok_or("table")?;
    let mut library = Library::default();
    bounds::declare(&mut library, &table).ok_or("declare")?;
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(Still),
    })
    .ok()
    .ok_or("world")?;
    let setup = EntitySetup {
        sets: vec![library.find_set("Attribute").ok_or("set")?.clone()],
        ..EntitySetup::default()
    };
    let unit = world.spawn(&setup).ok().ok_or("unit")?;
    let read = |world: &World, id| world.attributes(unit).and_then(|held| held.current(id));
    let set = |world: &mut World, id, value| world.set_base(unit, id, value).is_ok();
    assert!(set(&mut world, bounds::HEALTH, 150.0));
    assert_eq!(read(&world, bounds::HEALTH), Some(100.0));
    assert!(set(&mut world, bounds::HEALTH, -5.0));
    assert_eq!(read(&world, bounds::HEALTH), Some(0.0));
    assert!(set(&mut world, bounds::ENERGY, 10.0));
    assert_eq!(read(&world, bounds::ENERGY), Some(6.0));
    assert!(set(&mut world, bounds::HEALTH, 80.0));
    assert!(set(&mut world, bounds::MAXHEALTH, 50.0));
    assert_eq!(read(&world, bounds::HEALTH), Some(50.0));
    Ok(())
}
