use super::fixture::{
    ATTACK, Clamped, DEFENSE, DRIVER, FUEL, HEALTH, MANA, MAX_HEALTH, Outcome, Policy, SPEED,
    VEHICLE, declared, driver, driver_set, holding, set_base, term,
};
use gas_core::attributes::{
    AggregatorPolicy, AttributeError, AttributeRef, Attributes, ModifierOp, Profile, SetDefinition,
};
use std::rc::Rc;

fn vehicle() -> SetDefinition {
    SetDefinition {
        name: VEHICLE,
        attributes: vec![declared(HEALTH, 500.0), declared(FUEL, 80.0)],
        rules: Rc::new(Policy(AggregatorPolicy::All)),
    }
}

#[test]
fn contributions_compose_over_the_base_and_leave_it_alone() -> Outcome {
    let mut held = driver()?;
    assert_eq!(held.profile(), Profile::Native);
    held.add_contributions(&[
        term(ATTACK, ModifierOp::Add, 10.0, 1),
        term(ATTACK, ModifierOp::Multiply, 2.0, 1),
    ])?;
    let made = held.recompose(ATTACK)?;
    assert_eq!(
        (held.base(ATTACK), held.current(ATTACK)),
        (Some(10.0), Some(40.0))
    );
    assert!(made.current_changed && !made.base_changed);
    set_base(&mut held, ATTACK, 15.0)?;
    assert_eq!(held.current(ATTACK), Some(50.0), "a new base recomposes");
    held.remove_contributions_of(1);
    held.recompose(ATTACK)?;
    assert_eq!(
        (held.current(ATTACK), held.contribution_count()),
        (Some(15.0), 0)
    );
    Ok(())
}

#[test]
fn recompose_after_exact_retirement() -> Outcome {
    let mut held = driver()?;
    held.add_contributions(&[term(ATTACK, ModifierOp::Override, 50.0, 1)])?;
    held.add_contributions(&[term(ATTACK, ModifierOp::Override, 100.0, 2)])?;
    held.add_contributions(&[term(DEFENSE, ModifierOp::Add, 1.0, 2)])?;
    held.recompose_all(false, |_, _| {})?;
    assert_eq!(held.current(ATTACK), Some(100.0));
    held.remove_contributions_of(2);
    let mut moved = Vec::new();
    held.recompose_all(false, |id, made| {
        moved.push((id, made.map(|made| made.new_current)));
    })?;
    assert_eq!(
        moved,
        [(ATTACK, Ok(50.0)), (DEFENSE, Ok(5.0))],
        "in declaration order"
    );
    held.clear_contributions();
    held.recompose(ATTACK)?;
    assert_eq!(held.current(ATTACK), Some(10.0));
    Ok(())
}

#[test]
fn a_refused_composition_changes_nothing() -> Outcome {
    let mut held = driver()?;
    let ruinous = [
        term(ATTACK, ModifierOp::Add, 10.0, 1),
        term(ATTACK, ModifierOp::Divide, 0.0, 1),
    ];
    assert_eq!(
        held.validate(&ruinous),
        Err((ATTACK, AttributeError::DivisionByZero))
    );
    assert_eq!(held.validate(&ruinous[..1]), Ok(()));
    assert_eq!(
        held.validate(&[term(FUEL, ModifierOp::Add, 1.0, 1)]),
        Err((FUEL, AttributeError::NotFound))
    );
    held.add_contributions(&ruinous)?;
    assert_eq!(held.recompose(ATTACK), Err(AttributeError::DivisionByZero));
    assert_eq!(held.current(ATTACK), Some(10.0));
    assert_eq!(held.recompose(FUEL), Err(AttributeError::NotFound));
    Ok(())
}

#[test]
fn evaluation_stages_without_writing() -> Outcome {
    let mut held = driver()?;
    held.add_contributions(&[term(HEALTH, ModifierOp::Add, -30.0, 1)])?;
    let write = held.stage_base_write(HEALTH, -400.0)?;
    assert_eq!(
        (write.old_base(), write.requested(), write.committed()),
        (100.0, -400.0, 0.0)
    );
    let candidate = [term(HEALTH, ModifierOp::Add, -500.0, 2)];
    let reading = held.evaluate(HEALTH, None, &candidate, None)?;
    assert_eq!(
        (reading.raw, reading.value),
        (-430.0, 0.0),
        "clamped after composing"
    );
    let without = held.evaluate(HEALTH, None, &candidate, Some(1))?;
    assert_eq!(
        without.raw, -400.0,
        "the excluded application does not count"
    );
    let over_write = held.evaluate(HEALTH, Some(&write), &[], None)?;
    assert_eq!(over_write.raw, -30.0);
    assert_eq!(
        (held.base(HEALTH), held.current(HEALTH)),
        (Some(100.0), Some(100.0))
    );
    Ok(())
}

#[test]
fn initialization_seeds_clamps_and_reports_a_bad_base() -> Outcome {
    let mut set = driver_set(Rc::new(Clamped));
    set.attributes = vec![
        declared(MAX_HEALTH, 100.0),
        declared(HEALTH, 250.0),
        declared(MANA, f64::NAN),
    ];
    let mut held = Attributes::with_capacity(8, 8);
    let mut refused = Vec::new();
    held.adopt(&set, |id| refused.push(id))?;
    assert_eq!(refused, [MANA]);
    assert_eq!(held.current(HEALTH), Some(250.0), "seeded from its base");
    held.initialize(|_, _| {})?;
    assert_eq!(
        (held.base(HEALTH), held.current(HEALTH)),
        (Some(100.0), Some(100.0))
    );
    assert_eq!(held.base(MANA), Some(0.0));
    Ok(())
}

#[test]
fn a_name_that_means_two_things_needs_its_set() -> Outcome {
    let mut held = holding(&driver_set(Rc::new(Clamped)))?;
    assert!(!held.is_ambiguous(HEALTH));
    let handle = held.adopt(&vehicle(), |_| {})?;
    let bare = |attribute| AttributeRef {
        set: None,
        attribute,
    };
    let of = |set| AttributeRef {
        set: Some(set),
        attribute: HEALTH,
    };
    assert!(held.is_ambiguous(HEALTH) && !held.is_ambiguous(FUEL));
    assert_eq!(held.read(bare(HEALTH)), None);
    assert_eq!(held.read(bare(FUEL)).map(|read| read.current), Some(80.0));
    assert_eq!(held.read(of(DRIVER)).map(|read| read.base), Some(100.0));
    assert_eq!(held.read(of(VEHICLE)).map(|read| read.base), Some(500.0));
    assert_eq!(
        held.current(HEALTH),
        Some(100.0),
        "the first declaration answers"
    );
    assert!(held.release(handle) && !held.release(handle));
    assert!(!held.is_ambiguous(HEALTH) && held.current(FUEL).is_none());
    assert_eq!(held.read(of(VEHICLE)), None);
    Ok(())
}

#[test]
fn a_policy_comes_from_the_declaring_set() -> Outcome {
    let set = SetDefinition {
        name: DRIVER,
        attributes: vec![declared(SPEED, 100.0), declared(HEALTH, 100.0)],
        rules: Rc::new(Policy(AggregatorPolicy::MostNegative)),
    };
    let mut held = holding(&set)?;
    for attribute in [SPEED, HEALTH] {
        held.add_contributions(&[
            term(attribute, ModifierOp::Add, -30.0, 1),
            term(attribute, ModifierOp::Add, -10.0, 2),
        ])?;
    }
    held.recompose_all(false, |_, _| {})?;
    assert_eq!(
        (held.current(SPEED), held.current(HEALTH)),
        (Some(70.0), Some(60.0))
    );
    Ok(())
}

#[test]
fn full_storage_refuses_and_changes_nothing() -> Outcome {
    let mut held = Attributes::with_capacity(6, 2);
    held.adopt(&driver_set(Rc::new(Clamped)), |_| {})?;
    assert_eq!(held.adopt(&vehicle(), |_| {}), Err(AttributeError::Full));
    assert!(!held.is_ambiguous(HEALTH));
    let three = [term(ATTACK, ModifierOp::Add, 1.0, 1); 3];
    assert_eq!(held.add_contributions(&three), Err(AttributeError::Full));
    assert_eq!(held.contribution_count(), 0);
    Ok(())
}

#[test]
fn a_replicated_reading_is_written_as_it_arrives() -> Outcome {
    let mut held = driver()?;
    held.add_contributions(&[term(ATTACK, ModifierOp::Add, 5.0, 1)])?;
    let made = held.apply_replicated(ATTACK, Some(20.0), None)?;
    assert_eq!(
        (made.new_base, made.new_current),
        (20.0, 25.0),
        "composed here"
    );
    let made = held.apply_replicated(ATTACK, None, Some(99.0))?;
    assert_eq!((made.new_base, made.new_current), (20.0, 99.0));
    assert!(made.current_changed && !made.base_changed);
    assert_eq!(
        held.apply_replicated(ATTACK, Some(f64::NAN), None),
        Err(AttributeError::NonFinite)
    );
    assert_eq!(
        held.apply_replicated(FUEL, Some(1.0), None),
        Err(AttributeError::NotFound)
    );
    Ok(())
}

#[test]
fn a_meta_attribute_returns_to_zero() -> Outcome {
    let mut set = driver_set(Rc::new(Clamped));
    set.attributes[3].meta = true;
    let mut held = holding(&set)?;
    assert!(held.is_meta(DEFENSE) && !held.is_meta(ATTACK));
    held.clear_meta(DEFENSE);
    held.clear_meta(ATTACK);
    assert_eq!(
        (held.base(DEFENSE), held.current(DEFENSE)),
        (Some(0.0), Some(0.0))
    );
    assert_eq!(held.base(ATTACK), Some(10.0));
    Ok(())
}

#[test]
fn a_reading_up_to_a_channel_skips_the_clamp() -> Outcome {
    let mut held = driver()?;
    held.set_profile(Profile::ChannelFolded);
    let mut late = term(ATTACK, ModifierOp::Add, 1000.0, 1);
    late.channel = 3;
    held.add_contributions(&[term(ATTACK, ModifierOp::Add, -90.0, 1), late])?;
    let attack = AttributeRef {
        set: None,
        attribute: ATTACK,
    };
    assert_eq!(held.value_up_to_channel(attack, 1), Ok(-80.0));
    Ok(())
}
