//! A loadout is given whole or not at all, and taken back in reverse.

use super::fixture::{Script, ability, small};
use crate::attributes::fixture::{ATTACK, SPEED, VEHICLE, declared};
use crate::world::fixture::{Fail, Outcome, add, infinite};
use gas_core::attributes::SetDefinition;
use gas_core::world::{AbilitySet, AbilitySetEntry};
use std::rc::Rc;

fn loadout() -> AbilitySet {
    let script = Script::waiting();
    let set = SetDefinition {
        name: VEHICLE,
        attributes: vec![declared(SPEED, 30.0)],
        rules: Rc::new(crate::attributes::fixture::Clamped),
    };
    AbilitySet {
        attribute_sets: vec![set.into()],
        effects: vec![Rc::new(infinite(vec![add(ATTACK, 5.0)]))],
        abilities: vec![AbilitySetEntry {
            definition: Rc::new(ability(&script)),
            level: 2.0,
            input_id: Some(4),
        }],
    }
}

#[test]
fn a_set_is_given_and_taken_back_whole() -> Outcome {
    let mut rig = small()?;
    let mut given = rig
        .world
        .grant_set(rig.actor, &loadout(), 3.0)
        .ok_or(Fail::Missing)?;
    assert_eq!(rig.current(SPEED)?, 30.0);
    assert_eq!(rig.current(ATTACK)?, 15.0);
    let handle = given.abilities().next().ok_or(Fail::Missing)?;
    let held = rig.world.ability(handle).ok_or(Fail::Missing)?;
    assert_eq!((held.level, held.input_id), (6.0, Some(4)));

    assert!(rig.world.take_back_set(&mut given));
    assert!(rig.world.take_back_set(&mut given));
    assert_eq!(rig.current(ATTACK)?, 10.0);
    assert!(rig.current(SPEED).is_err());
    assert_eq!(rig.world.abilities(rig.actor).count(), 0);
    Ok(())
}

#[test]
fn a_set_that_cannot_be_given_leaves_nothing() -> Outcome {
    let mut rig = small()?;
    let script = Script::waiting();
    let mut broken = loadout();
    for _ in 0..8 {
        broken.abilities.push(AbilitySetEntry {
            definition: Rc::new(ability(&script)),
            level: 1.0,
            input_id: None,
        });
    }
    assert!(rig.world.grant_set(rig.actor, &broken, 1.0).is_none());
    assert_eq!(rig.current(ATTACK)?, 10.0);
    assert!(rig.current(SPEED).is_err());
    assert_eq!(rig.count(), 0);
    assert_eq!(rig.world.abilities(rig.actor).count(), 0);
    Ok(())
}
