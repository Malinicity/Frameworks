use super::fixture::{ATTACK, FUEL, HEALTH, Outcome, driver, set_base, term};
use gas_core::attributes::{AttributeRef, Attributes, ModifierOp};
use gas_core::effects::{
    CaptureActor, CaptureDefinition, CaptureError, CaptureLedger, CapturePolicy, CaptureValue,
};
use gas_core::identity::AttributeId;

use CaptureActor::{Source, Target};
use CapturePolicy::{Live, Snapshot};
use CaptureValue::{Base, Current};

fn of(
    actor: CaptureActor,
    attribute: AttributeId,
    value: CaptureValue,
    policy: CapturePolicy,
) -> CaptureDefinition {
    CaptureDefinition {
        actor,
        attribute: AttributeRef {
            set: None,
            attribute,
        },
        value,
        policy,
    }
}

#[test]
fn a_snapshot_reads_the_named_actor_and_value() -> Outcome {
    let (mut source, mut target) = (driver()?, driver()?);
    set_base(&mut source, ATTACK, 40.0)?;
    source.add_contributions(&[term(ATTACK, ModifierOp::Add, 100.0, 1)])?;
    source.recompose(ATTACK)?;
    set_base(&mut target, HEALTH, 60.0)?;
    target.add_contributions(&[term(HEALTH, ModifierOp::Add, 30.0, 1)])?;
    target.recompose(HEALTH)?;
    let table = [
        (of(Source, ATTACK, Base, Snapshot), 40.0),
        (of(Source, ATTACK, Current, Snapshot), 140.0),
        (of(Target, HEALTH, Base, Snapshot), 60.0),
        (of(Target, HEALTH, Current, Snapshot), 90.0),
    ];
    for (definition, expected) in table {
        let mut ledger = CaptureLedger::default();
        ledger.register(definition);
        assert!(ledger.snapshot(Source, Some(&source)));
        assert!(ledger.snapshot(Target, Some(&target)));
        assert_eq!(
            ledger.resolve(&definition, None, None),
            Ok(expected),
            "{definition:?}"
        );
    }
    Ok(())
}

#[test]
fn frozen_capture_ignores_later_change() -> Outcome {
    let mut source = driver()?;
    let definition = of(Source, ATTACK, Base, Snapshot);
    let mut ledger = CaptureLedger::default();
    ledger.register(definition);
    ledger.register(definition);
    assert!(ledger.snapshot(Source, Some(&source)));
    let copy = ledger.clone();
    set_base(&mut source, ATTACK, 999.0)?;
    assert!(ledger.snapshot(Source, Some(&source)), "taken once");
    assert_eq!(ledger.resolve(&definition, Some(&source), None), Ok(10.0));
    assert_eq!(copy.resolve(&definition, None, None), Ok(10.0));
    Ok(())
}

#[test]
fn live_capture_follows_change() -> Outcome {
    let mut target = driver()?;
    let definition = of(Target, HEALTH, Base, Live);
    let mut ledger = CaptureLedger::default();
    ledger.register(definition);
    assert!(ledger.snapshot(Target, None), "nothing to freeze");
    assert_eq!(ledger.resolve(&definition, None, Some(&target)), Ok(100.0));
    set_base(&mut target, HEALTH, 15.0)?;
    assert_eq!(ledger.resolve(&definition, None, Some(&target)), Ok(15.0));
    Ok(())
}

#[test]
fn a_capture_says_why_it_could_not_resolve() -> Outcome {
    let actor = driver()?;
    let ledger = CaptureLedger::default();
    let table: [(CaptureDefinition, Option<&Attributes>, CaptureError); 3] = [
        (
            of(Source, ATTACK, Current, Snapshot),
            None,
            CaptureError::SourceMissing,
        ),
        (
            of(Target, HEALTH, Current, Snapshot),
            None,
            CaptureError::TargetMissing,
        ),
        (
            of(Source, FUEL, Current, Snapshot),
            Some(&actor),
            CaptureError::NotFound,
        ),
    ];
    for (definition, reader, error) in table {
        assert_eq!(ledger.resolve(&definition, reader, reader), Err(error));
    }
    let mut missing = CaptureLedger::default();
    missing.register(of(Source, FUEL, Current, Snapshot));
    assert!(!missing.snapshot(Source, Some(&actor)));
    Ok(())
}
