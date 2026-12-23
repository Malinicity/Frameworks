//! What the compiler writes for turn-based rows and changes read from a source
//! attribute, run against the core.

#[allow(dead_code)]
mod duel {
    include!("../../compiler/tests/golden/duel.rs");
}

use gas_core::identity::EntityId;
use gas_core::library::Library;
use gas_core::signals::EventData;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{ActivationContext, EntitySetup, GrantOptions, Limits, World, WorldConfig};
use std::rc::Rc;

type Outcome = Result<(), Box<dyn std::error::Error>>;

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.5
    }
}

struct Rig {
    world: World,
    caster: EntityId,
    foe: EntityId,
    library: Library,
}

fn rig() -> Result<Rig, Box<dyn std::error::Error>> {
    let mut declarations = TagDeclarations::default();
    duel::tags(&mut declarations).ok_or("tags")?;
    let table = TagTable::build(&declarations).ok().ok_or("table")?;
    let mut library = Library::default();
    duel::declare(&mut library, &table).ok_or("declare")?;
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
    let caster = world.spawn(&setup).ok().ok_or("caster")?;
    let foe = world.spawn(&setup).ok().ok_or("foe")?;
    Ok(Rig {
        world,
        caster,
        foe,
        library,
    })
}

impl Rig {
    fn health(&self) -> Option<f64> {
        self.world
            .attributes(self.foe)
            .and_then(|held| held.current(duel::HEALTH))
    }

    /// From the caster onto the foe.
    fn apply(&mut self, name: &str) -> Outcome {
        let definition = Rc::clone(self.library.find_effect(name).ok_or("effect")?);
        let applied = self
            .world
            .apply(self.foe, Some(self.caster), &definition, 1.0);
        assert!(applied.is_ok(), "{:?}", applied.status);
        Ok(())
    }

    fn guarded(&self) -> bool {
        let tag = self.world.table().find("State.Guard");
        let held = self.world.tags(self.foe);
        tag.zip(held).is_some_and(|(tag, held)| held.count(tag) > 0)
    }
}

#[test]
fn a_turn_cooldown_lifts_when_its_turns_are_spent() -> Outcome {
    let mut rig = rig()?;
    let definition = Rc::clone(rig.library.find_ability("Jab").ok_or("ability")?);
    let jab = rig
        .world
        .grant(rig.caster, &definition, GrantOptions::default())
        .ok()
        .ok_or("grant")?;
    let tag = rig.world.table().find("Cooldown.Jab").ok_or("tag")?;
    let mut event = EventData::new(tag);
    event.target = Some(rig.foe);
    let aimed = || ActivationContext::from_event(event.clone());
    assert!(rig.world.try_activate(jab, aimed()).is_ok());
    // 500 - (attack 40 + 150).
    assert_eq!(rig.health(), Some(310.0));
    assert_eq!(rig.world.cooldown(jab).turns_remaining, 2);
    // Seconds are not turns.
    assert!(rig.world.advance(rig.caster, 60.0, None));
    assert!(rig.world.try_activate(jab, aimed()).is_err());
    assert!(!rig.world.advance_turns(rig.caster, 0));
    assert!(rig.world.advance_turns(rig.caster, 1));
    assert!(rig.world.try_activate(jab, aimed()).is_err());
    assert!(rig.world.advance_turns(rig.caster, 1));
    assert!(rig.world.try_activate(jab, aimed()).is_ok());
    assert_eq!(rig.health(), Some(120.0));
    Ok(())
}

#[test]
fn a_turn_based_effect_keeps_the_attribute_it_was_applied_with() -> Outcome {
    let mut rig = rig()?;
    rig.apply("Guard")?;
    rig.apply("Bleed")?;
    assert!(rig.world.set_base(rig.caster, duel::ATTACK, 100.0).is_ok());
    assert!(rig.world.advance_turns(rig.foe, 1));
    assert_eq!(rig.health(), Some(480.0));
    assert!(rig.guarded());
    assert!(rig.world.advance_turns(rig.foe, 1));
    assert!(!rig.guarded());
    assert!(rig.world.advance_turns(rig.foe, 5));
    // Three ticks of half the attack of 40, and none after the last turn.
    assert_eq!(rig.health(), Some(440.0));
    // A new application reads the attack of now.
    rig.apply("Punch")?;
    assert_eq!(rig.health(), Some(190.0));
    Ok(())
}
