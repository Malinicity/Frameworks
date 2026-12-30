//! An execution reads the tags of both sides, rolls on the random source of the
//! world and asks for effects.

use super::fixture::{Fail, add, instant, lasting, spawn};
use crate::attributes::fixture::{HEALTH, MANA};
use gas_core::effects::{EffectDefinition, EffectLink, ExecutionCalculation};
use gas_core::effects::{ExecutionContext, ExecutionOutput};
use gas_core::identity::EntityId;
use gas_core::tags::{TagDeclarations, TagId, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{Limits, World, WorldConfig};
use std::cell::Cell;
use std::rc::Rc;

/// Gives an eighth more at each draw and counts them.
struct Eighths(Rc<Cell<u8>>);

impl RandomSource for Eighths {
    fn randf(&mut self) -> f32 {
        self.0.set(self.0.get() + 1);
        f32::from(self.0.get()) * 0.125
    }
}

/// With both tags takes health by two rolls and asks for `critical`.
#[derive(Debug)]
struct Strike {
    of_source: TagId,
    of_target: TagId,
    critical: Rc<EffectDefinition>,
}

impl ExecutionCalculation for Strike {
    fn rolls(&self) -> usize {
        2
    }

    fn execute(&self, context: &ExecutionContext<'_>, output: &mut ExecutionOutput) {
        let [first, second] = context.rolls else {
            return;
        };
        if context.source_has(self.of_source) && context.target_has(self.of_target) {
            output.add(HEALTH, -(first * 16.0 + second * 8.0));
            let critical = EffectLink::Owned(Rc::clone(&self.critical));
            output.conditional.push(critical);
        }
    }
}

struct Duel {
    world: World,
    source: EntityId,
    target: EntityId,
    drawn: Rc<Cell<u8>>,
    strike: Rc<EffectDefinition>,
    keen: TagId,
    open: TagId,
}

impl Duel {
    fn new() -> Result<Self, Fail> {
        let mut table = TagTable::build(&TagDeclarations::default())?;
        // The rolls ask by the parent and the actors hold a child of it.
        let (keen, open) = (table.intern("Keen")?, table.intern("Open")?);
        let held = (table.intern("Keen.Edge")?, table.intern("Open.Flank")?);
        let drawn = Rc::new(Cell::new(0));
        let mut world = World::new(WorldConfig {
            limits: Limits::default(),
            table,
            random: Box::new(Eighths(Rc::clone(&drawn))),
        })?;
        let source = spawn(&mut world)?;
        let target = spawn(&mut world)?;
        let mut strike = instant(Vec::new());
        strike.executions = vec![Rc::new(Strike {
            of_source: keen,
            of_target: open,
            critical: Rc::new(instant(vec![add(MANA, -1.0)])),
        })];
        Ok(Self {
            world,
            source,
            target,
            drawn,
            strike: Rc::new(strike),
            keen: held.0,
            open: held.1,
        })
    }

    /// The health and the mana the target loses to `effect`.
    fn hit(&mut self, effect: &Rc<EffectDefinition>) -> Result<(f64, f64), Fail> {
        let read = |world: &World, attribute| {
            let held = world.attributes(self.target);
            held.and_then(|held| held.base(attribute))
                .ok_or(Fail::Missing)
        };
        let before = (read(&self.world, HEALTH)?, read(&self.world, MANA)?);
        let mut spec = self.world.make_spec(Some(self.source), effect, 1.0);
        self.world
            .apply_spec_to_target(self.source, &mut spec, self.target);
        let after = (read(&self.world, HEALTH)?, read(&self.world, MANA)?);
        Ok((before.0 - after.0, before.1 - after.1))
    }
}

#[test]
fn an_execution_reads_the_tags_rolls_and_asks_for_an_effect() -> Result<(), Fail> {
    let mut duel = Duel::new()?;
    let strike = Rc::clone(&duel.strike);
    // Without the tags the rolls are drawn and nothing is written.
    assert_eq!(duel.hit(&strike)?, (0.0, 0.0));
    assert_eq!(duel.drawn.get(), 2);
    duel.world.add_tag(duel.source, duel.keen);
    assert_eq!(duel.hit(&strike)?, (0.0, 0.0));
    duel.world.add_tag(duel.target, duel.open);
    // The fifth and sixth draws of the world: 0.625 * 16 + 0.75 * 8.
    assert_eq!(duel.hit(&strike)?, (16.0, 1.0));
    assert_eq!(duel.drawn.get(), 6);
    Ok(())
}

#[test]
fn nothing_is_drawn_for_an_effect_that_names_no_roll() -> Result<(), Fail> {
    let mut duel = Duel::new()?;
    let plain = Rc::new(instant(vec![add(HEALTH, -3.0)]));
    let held = Rc::new(lasting(Vec::new(), 1.0));
    assert_eq!(duel.hit(&plain)?, (3.0, 0.0));
    duel.hit(&held)?;
    assert_eq!(duel.drawn.get(), 0);
    Ok(())
}
