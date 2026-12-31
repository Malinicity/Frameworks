//! Live magnitudes, executions, execute rules and changes to held effects.

use super::fixture::*;
use crate::attributes::fixture::{
    ATTACK, Clamped, DEFENSE, DRIVER, HEALTH, MANA, declared, driver_set,
};
use gas_core::attributes::{AttributeRef, Attributes, ModifierOp, SetDefinition, SetId};
use gas_core::effects::{
    ApplicationStatus, CaptureActor, CaptureDefinition, CapturePolicy, CaptureValue,
    EffectDefinition, EffectRefusal, EvaluationStatus, ExecuteData, ExecuteRules,
    ExecutionCalculation, ExecutionContext, ExecutionOutput, Modifier, ScopedModifier,
};
use gas_core::identity::{AttributeId, EntityId};
use gas_core::magnitudes::{
    AttributeBased, Calculation, Custom, Magnitude, MagnitudeCalculation, MagnitudeContext,
    MagnitudeError, Scalable, SetByCaller, Shape,
};
use gas_core::tags::TagQuery;
use gas_core::world::{EntitySetup, Notice, SetSetup};
use std::rc::Rc;

fn capture(
    actor: CaptureActor,
    attribute: AttributeId,
    policy: CapturePolicy,
) -> CaptureDefinition {
    CaptureDefinition {
        actor,
        attribute: AttributeRef {
            set: None,
            attribute,
        },
        value: CaptureValue::Current,
        policy,
    }
}

fn following(target: AttributeId, read: CaptureDefinition) -> Modifier {
    Modifier {
        magnitude: Magnitude::AttributeBased(Box::new(AttributeBased {
            capture: read,
            calculation: Calculation::Magnitude,
            shape: Shape {
                coefficient: Some(Scalable::flat(2.0)),
                pre_add: None,
                post_add: None,
            },
            curve: None,
            source_requirements: TagQuery::default(),
            target_requirements: TagQuery::default(),
        })),
        ..add(target, 0.0)
    }
}

#[test]
fn a_live_magnitude_follows_and_a_snapshot_stays() -> Outcome {
    let cases = [(CapturePolicy::Live, 40.0), (CapturePolicy::Snapshot, 20.0)];
    for (policy, expected) in cases {
        let mut rig = rig()?;
        let read = capture(CaptureActor::Target, DEFENSE, policy);
        rig.hold(infinite(vec![following(ATTACK, read)]))?;
        assert_eq!(rig.current(ATTACK)?, 20.0);
        rig.set_base(DEFENSE, 15.0)?;
        assert_eq!(rig.current(ATTACK)?, expected);
    }
    Ok(())
}

#[test]
fn a_live_magnitude_keeps_its_last_reading_when_the_source_leaves() -> Outcome {
    let mut rig = rig()?;
    let source = spawn(&mut rig.world)?;
    let read = capture(CaptureActor::Source, DEFENSE, CapturePolicy::Live);
    let boost = Rc::new(infinite(vec![following(ATTACK, read)]));
    rig.world.apply(rig.actor, Some(source), &boost, 1.0);
    assert_eq!(rig.world.set_base(source, DEFENSE, 10.0), Ok(()));
    assert_eq!(rig.current(ATTACK)?, 30.0);
    assert!(rig.world.dispose(source).is_ok());
    rig.set_base(DEFENSE, 100.0)?;
    assert_eq!(rig.current(ATTACK)?, 30.0);
    Ok(())
}

#[test]
fn a_live_magnitude_of_its_own_attribute_is_refused() -> Outcome {
    let mut rig = rig()?;
    let read = capture(CaptureActor::Target, ATTACK, CapturePolicy::Live);
    let refused = rig.apply(infinite(vec![following(ATTACK, read)]));
    assert!(matches!(
        refused.status,
        ApplicationStatus::EvaluationFailed(refusal)
            if refusal.status == EvaluationStatus::LiveMagnitudeCycle
    ));
    Ok(())
}

/// A calculation of a game's own: what it captures, as it is.
#[derive(Debug)]
struct Echo([CaptureDefinition; 1]);

impl MagnitudeCalculation for Echo {
    fn required_captures(&self) -> &[CaptureDefinition] {
        &self.0
    }

    fn calculate(&self, context: &MagnitudeContext<'_>) -> Result<f64, MagnitudeError> {
        context.captured(&self.0[0])
    }
}

fn echoing(target: AttributeId, read: AttributeId, policy: CapturePolicy) -> Modifier {
    Modifier {
        magnitude: Magnitude::Custom(Custom {
            calculation: Rc::new(Echo([capture(CaptureActor::Target, read, policy)])),
            shape: Shape::default(),
            curve: None,
        }),
        ..add(target, 0.0)
    }
}

#[test]
fn a_custom_calculation_follows_what_it_reads_live() -> Outcome {
    // ATTACK starts at 10 and DEFENSE at 5.
    let cases = [(CapturePolicy::Live, 25.0), (CapturePolicy::Snapshot, 15.0)];
    for (policy, expected) in cases {
        let mut rig = rig()?;
        rig.hold(infinite(vec![echoing(ATTACK, DEFENSE, policy)]))?;
        assert_eq!(rig.current(ATTACK)?, 15.0);
        rig.set_base(DEFENSE, 15.0)?;
        assert_eq!(rig.current(ATTACK)?, expected);
    }
    Ok(())
}

#[test]
fn a_custom_calculation_reads_what_its_own_effect_moved() -> Outcome {
    let mut rig = rig()?;
    // MANA reads ATTACK, which the modifier before it of the same effect raises.
    let raised = add(ATTACK, 5.0);
    let read = echoing(MANA, ATTACK, CapturePolicy::Live);
    rig.hold(infinite(vec![raised, read]))?;
    assert_eq!(rig.current(ATTACK)?, 15.0);
    assert_eq!(rig.current(MANA)?, 65.0);
    Ok(())
}

/// Damage as attack over defense, with the attack doubled for this formula.
#[derive(Debug)]
struct Strike {
    captures: [CaptureDefinition; 2],
    scoped: [ScopedModifier; 1],
}

impl ExecutionCalculation for Strike {
    fn required_captures(&self) -> &[CaptureDefinition] {
        &self.captures
    }

    fn scoped_modifiers(&self) -> &[ScopedModifier] {
        &self.scoped
    }

    fn execute(&self, context: &ExecutionContext<'_>, output: &mut ExecutionOutput) {
        let [attack, defense] = &self.captures;
        let (Ok(attack), Ok(defense)) = (context.captured(attack), context.captured(defense))
        else {
            return;
        };
        output.add(HEALTH, defense - attack);
    }
}

fn strike() -> Strike {
    Strike {
        captures: [
            capture(CaptureActor::Source, ATTACK, CapturePolicy::Snapshot),
            capture(CaptureActor::Target, DEFENSE, CapturePolicy::Snapshot),
        ],
        scoped: [ScopedModifier {
            attribute: ATTACK,
            operation: ModifierOp::Multiply,
            magnitude: Some(Magnitude::Scalable(Scalable::flat(2.0))),
            channel: 0,
            source_requirements: TagQuery::default(),
            target_requirements: TagQuery::default(),
        }],
    }
}

#[test]
fn an_execution_reads_captures_through_its_scoped_modifiers() -> Outcome {
    let mut rig = rig()?;
    let mut hit = instant(Vec::new());
    hit.executions.push(Rc::new(strike()));
    assert!(rig.apply(hit).is_ok());
    assert_eq!(rig.base(HEALTH)?, 85.0);
    assert_eq!(rig.base(ATTACK)?, 10.0);
    Ok(())
}

const SHIELD: AttributeId = AttributeId::new(20);
const INCOMING: AttributeId = AttributeId::new(21);
const WARDED: SetId = SetId::new(3);

/// Turns incoming damage into lost shield first and health after.
#[derive(Debug)]
struct Warding;

impl ExecuteRules for Warding {
    fn pre_execute(&self, data: &mut ExecuteData<'_>, _: &Attributes) -> bool {
        data.requested < 500.0 && data.propose(data.requested * 0.5)
    }

    fn post_execute(
        &self,
        data: &ExecuteData<'_>,
        held: &Attributes,
        writes: &mut Vec<(AttributeId, f64)>,
    ) {
        let (Some(shield), Some(health)) = (held.base(SHIELD), held.base(HEALTH)) else {
            return;
        };
        let damage = data.committed();
        let absorbed = damage.min(shield);
        writes.push((SHIELD, shield - absorbed));
        writes.push((HEALTH, health - (damage - absorbed)));
    }
}

fn warded(rig: &mut Rig) -> Result<EntityId, Fail> {
    let mut meta = declared(INCOMING, 0.0);
    meta.meta = true;
    Ok(rig.world.spawn(&EntitySetup {
        sets: vec![
            driver_set(Rc::new(Clamped)).into(),
            SetSetup {
                definition: SetDefinition {
                    name: WARDED,
                    attributes: vec![declared(SHIELD, 10.0), meta],
                    rules: Rc::new(Clamped),
                },
                execute: Some(Rc::new(Warding)),
            },
        ],
        ..EntitySetup::default()
    })?)
}

#[test]
fn execute_rules_reshape_a_write_and_meta_values_are_dropped() -> Outcome {
    assert_ne!(DRIVER, WARDED);
    let mut rig = rig()?;
    let target = warded(&mut rig)?;
    let hit = Rc::new(instant(vec![add(INCOMING, 30.0)]));
    assert!(rig.world.apply(target, None, &hit, 1.0).is_ok());
    let held = rig.world.attributes(target).ok_or(Fail::Missing)?;
    assert_eq!(held.base(SHIELD), Some(0.0));
    assert_eq!(held.base(HEALTH), Some(95.0));
    assert_eq!(held.base(INCOMING), Some(0.0));
    Ok(())
}

#[test]
fn execute_rules_can_refuse_the_whole_application() -> Outcome {
    let mut rig = rig()?;
    let target = warded(&mut rig)?;
    let hit = Rc::new(instant(vec![add(MANA, -10.0), add(INCOMING, 900.0)]));
    let refused = rig.world.apply(target, None, &hit, 1.0);
    assert!(matches!(
        refused.status,
        ApplicationStatus::EvaluationFailed(refusal)
            if refusal.status == EvaluationStatus::ExecuteRejected
    ));
    let held = rig.world.attributes(target).ok_or(Fail::Missing)?;
    assert_eq!(held.base(MANA), Some(50.0));
    assert_eq!(held.base(SHIELD), Some(10.0));
    Ok(())
}

#[test]
fn a_meta_attribute_cannot_hold_a_contribution() -> Outcome {
    let mut rig = rig()?;
    let target = warded(&mut rig)?;
    let boost = Rc::new(infinite(vec![add(INCOMING, 1.0)]));
    let refused = rig.world.apply(target, None, &boost, 1.0);
    assert!(matches!(
        refused.status,
        ApplicationStatus::EvaluationFailed(refusal)
            if refusal.status == EvaluationStatus::MetaAttributeCannotPersist
    ));
    Ok(())
}

#[test]
fn a_held_effect_takes_a_new_value_from_its_caller() -> Outcome {
    let mut rig = rig()?;
    let tag = rig.tags.marked;
    let boost: EffectDefinition = lasting(
        vec![Modifier {
            magnitude: Magnitude::SetByCaller(SetByCaller {
                tag,
                default: 0.0,
                required: true,
            }),
            ..add(ATTACK, 0.0)
        }],
        5.0,
    );
    let boost = Rc::new(boost);
    let missing = rig.share(&boost);
    assert!(matches!(
        missing.status,
        ApplicationStatus::EvaluationFailed(refusal)
            if refusal.status == EvaluationStatus::MissingSetByCaller
    ));
    let mut spec = rig.world.make_spec(None, &boost, 1.0);
    assert!(spec.set_by_caller(tag, 4.0));
    let handle = rig
        .world
        .apply_spec(rig.actor, &mut spec)
        .handle
        .ok_or(Fail::Missing)?;
    assert_eq!(rig.current(ATTACK)?, 14.0);
    assert_eq!(rig.world.set_effect_duration(handle, 9.0), Ok(()));
    assert_eq!(
        rig.world.set_effect_duration(handle, 0.0),
        Err(EffectRefusal::InvalidValue)
    );
    assert_eq!(
        rig.world.set_stack_count(handle, 0),
        Err(EffectRefusal::InvalidValue)
    );
    assert_eq!(rig.world.update_set_by_caller(handle, tag, 8.0), Ok(()));
    let timed = rig
        .heard
        .count(|notice| matches!(notice, Notice::TimeChanged { .. }));
    assert_eq!(timed, 2);
    assert_eq!(rig.world.remove_effect(handle, None), Ok(()));
    assert_eq!(
        rig.world.remove_effect(handle, None),
        Err(EffectRefusal::HandleNotFound)
    );
    Ok(())
}
