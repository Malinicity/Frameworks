use super::fixture::{
    Bounded, DEFENSE, HEALTH, MANA, MAX_HEALTH, Outcome, driver_set, holding, set_base, term,
};
use gas_core::attributes::{AttributeError, Attributes, ModifierOp};
use gas_core::identity::AttributeId;
use std::rc::Rc;

const CHAIN: &[(AttributeId, AttributeId)] = &[(HEALTH, MAX_HEALTH), (MANA, HEALTH)];

#[test]
fn dependent_clamp_follows_upper_bound() -> Outcome {
    let mut held = holding(&driver_set(Rc::new(Bounded(CHAIN))))?;
    assert_eq!(
        (held.base(HEALTH), held.base(MANA)),
        (Some(100.0), Some(50.0))
    );
    let write = held.stage_base_write(MAX_HEALTH, 30.0)?;
    assert!(held.commit_batch(&[write]));
    let mut seen = Vec::new();
    held.recompose_all(false, |id, _| seen.push(id))?;
    for id in [MAX_HEALTH, HEALTH, MANA] {
        assert_eq!(
            (held.base(id), held.current(id)),
            (Some(30.0), Some(30.0)),
            "{id:?}"
        );
    }
    assert_eq!(
        seen,
        [MAX_HEALTH, HEALTH, MANA],
        "currents settle afterwards"
    );
    Ok(())
}

#[test]
fn a_bound_settles_before_what_it_holds() -> Outcome {
    let mut held = holding(&driver_set(Rc::new(Bounded(CHAIN))))?;
    held.add_contributions(&[term(MAX_HEALTH, ModifierOp::Add, -80.0, 1)])?;
    let mut order = Vec::new();
    held.recompose_all(false, |id, _| order.push(id))?;
    assert_eq!(order, [MAX_HEALTH, HEALTH, MANA]);
    assert_eq!(
        (held.current(HEALTH), held.current(MANA)),
        (Some(20.0), Some(20.0))
    );
    Ok(())
}

#[test]
fn a_contribution_cannot_pass_the_bound() -> Outcome {
    let mut held = holding(&driver_set(Rc::new(Bounded(CHAIN))))?;
    held.add_contributions(&[term(HEALTH, ModifierOp::Add, 40.0, 1)])?;
    held.recompose_all(false, |_, _| {})?;
    assert_eq!(
        (held.base(HEALTH), held.current(HEALTH)),
        (Some(100.0), Some(100.0))
    );
    held.add_contributions(&[term(MAX_HEALTH, ModifierOp::Add, 100.0, 2)])?;
    held.recompose_all(false, |_, _| {})?;
    assert_eq!(held.current(HEALTH), Some(140.0));
    // A prediction moves only what is shown.
    set_base(&mut held, HEALTH, 90.0)?;
    held.remove_contributions_of(2);
    held.recompose_all(true, |_, _| {})?;
    assert_eq!(
        (held.base(HEALTH), held.current(HEALTH)),
        (Some(90.0), Some(100.0))
    );
    Ok(())
}

#[test]
fn a_cycle_or_a_missing_bound_refuses_before_any_write() -> Outcome {
    const CYCLE: &[(AttributeId, AttributeId)] = &[(HEALTH, MANA), (MANA, HEALTH)];
    const MISSING: &[(AttributeId, AttributeId)] = &[(DEFENSE, AttributeId::new(40))];
    for bounds in [CYCLE, MISSING] {
        let mut held = Attributes::with_capacity(8, 8);
        held.adopt(&driver_set(Rc::new(Bounded(bounds))), |_| {})?;
        let write = held.stage_base_write(HEALTH, 20.0)?;
        assert!(!held.commit_batch(&[write]));
        assert_eq!(held.base(HEALTH), Some(100.0));
        assert_eq!(
            held.recompose_all(false, |_, _| {}),
            Err(AttributeError::InvalidOperation)
        );
    }
    Ok(())
}
