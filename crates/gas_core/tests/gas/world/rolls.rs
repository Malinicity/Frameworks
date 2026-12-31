//! An execution reads the tags of both sides, rolls on the random source of the
//! world and asks for effects.

use super::fixture::{Fail, add, instant, lasting, spawn};
use crate::attributes::fixture::{HEALTH, MANA};
use gas_core::effects::{Component, EffectDefinition, EffectLink, ExecutionCalculation};
use gas_core::effects::{ExecutionContext, ExecutionOutput};
use gas_core::identity::EntityId;
use gas_core::tags::{TagDeclarations, TagId, TagTable};
use gas_core::values::{RandomSource, RandomStream};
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
        let drawn = Rc::new(Cell::new(0));
        let mut duel = Self::with(Box::new(Eighths(Rc::clone(&drawn))))?;
        duel.drawn = drawn;
        Ok(duel)
    }

    /// The same duel on `random`; `drawn` counts only for the source of `new`.
    fn with(random: Box<dyn RandomSource>) -> Result<Self, Fail> {
        let mut table = TagTable::build(&TagDeclarations::default())?;
        // The rolls ask by the parent and the actors hold a child of it.
        let (keen, open) = (table.intern("Keen")?, table.intern("Open")?);
        let held = (table.intern("Keen.Edge")?, table.intern("Open.Flank")?);
        let mut world = World::new(WorldConfig {
            limits: Limits::default(),
            table,
            random,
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
            drawn: Rc::default(),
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

/// What three strikes and then eight throws of an even chance give, and where the stream
/// is left.
fn fight(duel: &mut Duel) -> Result<(Vec<f64>, Vec<bool>, u64), Fail> {
    let strike = Rc::clone(&duel.strike);
    let mut hits = Vec::new();
    for _ in 0..3 {
        hits.push(duel.hit(&strike)?.0);
    }
    let mut chance = instant(vec![add(MANA, -1.0)]);
    chance.components = vec![Component::Chance(0.5)];
    let chance = Rc::new(chance);
    let mut taken = Vec::new();
    for _ in 0..8 {
        taken.push(duel.hit(&chance)?.1 > 0.0);
    }
    Ok((hits, taken, stream(duel)?.state()))
}

fn stream(duel: &mut Duel) -> Result<&mut RandomStream, Fail> {
    duel.world.random_stream().ok_or(Fail::Missing)
}

/// A duel whose tags let the strike through, on a stream that starts at `seed`.
fn seeded(seed: u64) -> Result<Duel, Fail> {
    let mut duel = Duel::with(Box::new(RandomStream::new(seed)))?;
    duel.world.add_tag(duel.source, duel.keen);
    duel.world.add_tag(duel.target, duel.open);
    Ok(duel)
}

#[test]
fn a_fight_goes_again_the_same_from_the_state_that_was_kept() -> Result<(), Fail> {
    let mut played = seeded(7)?;
    let strike = Rc::clone(&played.strike);
    played.hit(&strike)?;
    // What a save keeps in the middle of a fight.
    let kept = stream(&mut played)?.state();
    let first = fight(&mut played)?;
    assert_ne!(first.2, kept);
    assert_ne!(first.0.first(), first.0.get(1));
    // The throws of `Chance` are draws of the same stream, and go both ways here.
    assert!(first.1.contains(&true) && first.1.contains(&false));
    // Another run of the game, seeded otherwise, loads the save.
    let mut loaded = seeded(99)?;
    loaded.hit(&strike)?;
    stream(&mut loaded)?.set_state(kept);
    assert_eq!(fight(&mut loaded)?, first);
    // And a seed alone gives one fight, another seed another.
    assert_eq!(fight(&mut seeded(7)?)?, fight(&mut seeded(7)?)?);
    assert_ne!(fight(&mut seeded(7)?)?.0, fight(&mut seeded(8)?)?.0);
    Ok(())
}

#[test]
fn the_stream_is_splitmix64_and_a_source_without_one_says_so() -> Result<(), Fail> {
    let mut stream = RandomStream::new(0);
    // The first output of the reference generator from 0, cut to the 24 bits of an f32.
    let first = 0xE220_A839_7B1D_CDAF_u64 >> 40;
    assert_eq!(stream.randf(), first as f32 / 16_777_216.0);
    assert_eq!(stream.state(), 0x9E37_79B9_7F4A_7C15);
    for output in [0x6E78_9E6A_A1B9_65F4_u64, 0x06C4_5D18_8009_454F] {
        assert_eq!(stream.randf(), (output >> 40) as f32 / 16_777_216.0);
    }
    assert!(Duel::new()?.world.random_stream().is_none());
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
