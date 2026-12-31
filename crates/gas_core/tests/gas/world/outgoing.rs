//! A spec made when something is released and applied when it arrives.

use super::fixture::*;
use crate::attributes::fixture::{ATTACK, DEFENSE, HEALTH};
use gas_core::attributes::{AttributeRef, ModifierOp};
use gas_core::effects::{
    CaptureActor, CaptureDefinition, CapturePolicy, CaptureValue, EffectDefinition,
    ExecutionCalculation, ExecutionContext, ExecutionOutput, ScopedModifier,
};
use gas_core::identity::{AttributeId, EntityId};
use gas_core::magnitudes::{AttributeBased, Calculation, Magnitude, Scalable, Shape};
use gas_core::tags::{TagId, TagQuery};
use gas_core::world::{EntitySetup, World};
use std::rc::Rc;

fn capture(actor: CaptureActor, attribute: AttributeId) -> CaptureDefinition {
    CaptureDefinition {
        actor,
        attribute: AttributeRef {
            set: None,
            attribute,
        },
        value: CaptureValue::Current,
        policy: match actor {
            CaptureActor::Source => CapturePolicy::Snapshot,
            CaptureActor::Target => CapturePolicy::Live,
        },
    }
}

/// Takes from health what the caller and the source's attack bring past the
/// target's defense, twice that when the source had the tag.
#[derive(Debug)]
struct Blow {
    captures: [CaptureDefinition; 2],
    power: TagId,
    marked: TagId,
}

impl ExecutionCalculation for Blow {
    fn required_captures(&self) -> &[CaptureDefinition] {
        &self.captures
    }

    fn execute(&self, context: &ExecutionContext<'_>, output: &mut ExecutionOutput) {
        let [attack, defense] = &self.captures;
        let (Ok(attack), Ok(defense)) = (context.captured(attack), context.captured(defense))
        else {
            return;
        };
        let power: f64 = context.spec.caller(self.power).into_iter().sum();
        let factor = if context.source_has(self.marked) {
            2.0
        } else {
            1.0
        };
        output.add(HEALTH, -(attack + power - defense) * factor);
    }
}

struct Shot {
    rig: Rig,
    source: EntityId,
    blow: Rc<EffectDefinition>,
}

/// A source with 30 of attack aimed at the actor, who has 10 of defense.
fn shot() -> Result<Shot, Fail> {
    let mut rig = rig()?;
    let source = spawn(&mut rig.world)?;
    rig.world.set_base(source, ATTACK, 30.0)?;
    rig.set_base(DEFENSE, 10.0)?;
    let mut blow = instant(Vec::new());
    blow.executions = vec![Rc::new(Blow {
        captures: [
            capture(CaptureActor::Source, ATTACK),
            capture(CaptureActor::Target, DEFENSE),
        ],
        power: rig.tags.burning,
        marked: rig.tags.marked,
    })];
    Ok(Shot {
        rig,
        source,
        blow: Rc::new(blow),
    })
}

fn health(world: &World, entity: EntityId) -> Result<f64, Fail> {
    world
        .attributes(entity)
        .and_then(|held| held.current(HEALTH))
        .ok_or(Fail::Missing)
}

#[test]
fn an_outgoing_spec_reads_its_source_as_it_was_when_made() -> Outcome {
    let mut shot = shot()?;
    let world = &mut shot.rig.world;
    let before = health(world, shot.rig.actor)?;
    let mut spec = world
        .make_outgoing_spec(shot.source, &shot.blow, 1.0)
        .ok_or(Fail::Missing)?;
    // Between release and impact the source grows and is marked.
    world.set_base(shot.source, ATTACK, 500.0)?;
    world.add_tag(shot.source, shot.rig.tags.marked);
    assert!(world.apply_spec(shot.rig.actor, &mut spec).is_ok());
    assert_eq!(health(world, shot.rig.actor)?, before - 20.0);
    Ok(())
}

#[test]
fn the_target_is_read_at_each_impact_and_the_callers_of_the_moment() -> Outcome {
    let mut shot = shot()?;
    let power = shot.rig.tags.burning;
    let world = &mut shot.rig.world;
    let second = spawn(world)?;
    world.set_base(second, DEFENSE, 10.0)?;
    let mut spec = world
        .make_outgoing_spec(shot.source, &shot.blow, 1.0)
        .ok_or(Fail::Missing)?;
    world.set_base(shot.source, ATTACK, 500.0)?;

    let before = health(world, shot.rig.actor)?;
    world.set_base(shot.rig.actor, DEFENSE, 25.0)?;
    assert!(spec.set_by_caller(power, 2.0));
    assert!(world.apply_spec(shot.rig.actor, &mut spec).is_ok());
    assert_eq!(health(world, shot.rig.actor)?, before - 7.0);

    let other = health(world, second)?;
    assert!(spec.set_by_caller(power, 4.0));
    assert!(world.apply_spec(second, &mut spec).is_ok());
    assert_eq!(health(world, second)?, other - 24.0);
    Ok(())
}

#[test]
fn an_outgoing_spec_arrives_though_its_source_is_gone() -> Outcome {
    let mut shot = shot()?;
    let world = &mut shot.rig.world;
    let before = health(world, shot.rig.actor)?;
    let mut spec = world
        .make_outgoing_spec(shot.source, &shot.blow, 1.0)
        .ok_or(Fail::Missing)?;
    assert!(world.dispose(shot.source).is_ok());
    assert!(world.apply_spec(shot.rig.actor, &mut spec).is_ok());
    assert_eq!(health(world, shot.rig.actor)?, before - 20.0);
    Ok(())
}

/// The source's attack, with its own defense added by a modifier of the
/// execution alone.
#[derive(Debug)]
struct Braced {
    captures: [CaptureDefinition; 1],
    scoped: [ScopedModifier; 1],
}

impl ExecutionCalculation for Braced {
    fn required_captures(&self) -> &[CaptureDefinition] {
        &self.captures
    }

    fn scoped_modifiers(&self) -> &[ScopedModifier] {
        &self.scoped
    }

    fn execute(&self, context: &ExecutionContext<'_>, output: &mut ExecutionOutput) {
        let [attack] = &self.captures;
        if let Ok(attack) = context.captured(attack) {
            output.add(HEALTH, -attack);
        }
    }
}

#[test]
fn what_a_scoped_modifier_reads_of_the_source_is_read_when_made() -> Outcome {
    let mut shot = shot()?;
    let world = &mut shot.rig.world;
    let mut blow = instant(Vec::new());
    blow.executions = vec![Rc::new(Braced {
        captures: [capture(CaptureActor::Source, ATTACK)],
        scoped: [ScopedModifier {
            attribute: ATTACK,
            operation: ModifierOp::Add,
            magnitude: Some(Magnitude::AttributeBased(Box::new(AttributeBased {
                capture: capture(CaptureActor::Source, DEFENSE),
                calculation: Calculation::Magnitude,
                shape: Shape {
                    coefficient: Some(Scalable::flat(1.0)),
                    pre_add: None,
                    post_add: None,
                },
                curve: None,
                source_requirements: TagQuery::default(),
                target_requirements: TagQuery::default(),
            }))),
            channel: 0,
            source_requirements: TagQuery::default(),
            target_requirements: TagQuery::default(),
        }],
    })];
    let before = health(world, shot.rig.actor)?;
    let mut spec = world
        .make_outgoing_spec(shot.source, &Rc::new(blow), 1.0)
        .ok_or(Fail::Missing)?;
    world.set_base(shot.source, DEFENSE, 100.0)?;
    assert!(world.apply_spec(shot.rig.actor, &mut spec).is_ok());
    assert_eq!(health(world, shot.rig.actor)?, before - 35.0);
    Ok(())
}

#[test]
fn no_spec_is_made_of_a_source_that_cannot_be_read() -> Outcome {
    let mut shot = shot()?;
    let world = &mut shot.rig.world;
    // An entity without the attribute the effect takes from its source: were a
    // spec made of it, it would be read at the impact instead.
    let bare = world.spawn(&EntitySetup::default())?;
    assert!(world.make_outgoing_spec(bare, &shot.blow, 1.0).is_none());
    assert!(world.dispose(shot.source).is_ok());
    assert!(
        world
            .make_outgoing_spec(shot.source, &shot.blow, 1.0)
            .is_none()
    );
    Ok(())
}
