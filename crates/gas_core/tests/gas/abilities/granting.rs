//! Taking an ability, keeping it and losing it.

use super::fixture::{Script, Step, ability, small};
use crate::world::fixture::{Fail, Outcome};
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, ActivationPolicy, Flow, GrantError, GrantOptions,
    InstancingPolicy, RemovalPolicy,
};
use std::cell::Cell;
use std::rc::Rc;

#[test]
fn grant_retire_and_regrant() -> Outcome {
    let mut rig = small()?;
    let script = Script::waiting();
    let first = rig.give(ability(&script))?;
    rig.start(first)?;
    assert_eq!(
        rig.world
            .remove_ability(first, RemovalPolicy::CancelImmediately),
        Ok(())
    );
    assert_eq!(
        script.steps.borrow().as_slice(),
        [
            Step::Granted,
            Step::Activated,
            Step::Removed,
            Step::Ended(true)
        ]
    );
    assert!(!rig.granted(first));
    assert!(
        rig.world
            .remove_ability(first, RemovalPolicy::CancelImmediately)
            .is_err()
    );
    let second = rig.give(ability(&script))?;
    assert_ne!(first, second);
    assert!(rig.start(first).is_err());
    rig.start(second)?;
    assert_eq!(rig.world.abilities(rig.actor).count(), 1);
    Ok(())
}

#[test]
fn removal_after_the_active_end_waits_and_takes_no_new_activation() -> Outcome {
    let mut rig = small()?;
    let script = Script::waiting();
    let handle = rig.give(ability(&script))?;
    rig.start(handle)?;
    assert_eq!(
        rig.world
            .remove_ability(handle, RemovalPolicy::AfterActiveEnd),
        Ok(())
    );
    assert!(rig.granted(handle));
    assert!(rig.start(handle).is_err());
    rig.world.end_ability(handle, true);
    assert!(!rig.granted(handle));
    assert_eq!(script.told(Step::Removed), 1);
    Ok(())
}

#[test]
fn give_and_activate_once_leaves_nothing_behind() -> Outcome {
    let mut rig = small()?;
    let script = Rc::new(Script::default());
    let done = rig.world.give_and_activate_once(
        rig.actor,
        &Rc::new(ability(&script)),
        GrantOptions::default(),
    );
    assert!(done.is_ok());
    assert_eq!(rig.world.abilities(rig.actor).count(), 0);

    let waiting = Script::waiting();
    rig.world
        .give_and_activate_once(
            rig.actor,
            &Rc::new(ability(&waiting)),
            GrantOptions::default(),
        )
        .map_err(|_| Fail::Missing)?;
    assert_eq!(rig.world.abilities(rig.actor).count(), 1);
    rig.world.cancel_all_abilities(rig.actor);
    assert_eq!(rig.world.abilities(rig.actor).count(), 0);
    Ok(())
}

#[test]
fn a_grant_that_cannot_be_made_is_refused_and_changes_nothing() -> Outcome {
    let mut rig = small()?;
    let script = Rc::new(Script::default());
    let mut passive_per_execution = ability(&script);
    passive_per_execution.activation_policy = ActivationPolicy::Passive;
    passive_per_execution.instancing_policy = InstancingPolicy::PerExecution;
    let refused = rig.world.grant(
        rig.actor,
        &Rc::new(passive_per_execution),
        GrantOptions::default(),
    );
    assert_eq!(refused, Err(GrantError::Invalid));

    let unbuildable = AbilityDefinition::new(Rc::new(|| None));
    let refused = rig
        .world
        .grant(rig.actor, &Rc::new(unbuildable), GrantOptions::default());
    assert_eq!(refused, Err(GrantError::Instantiation));

    for _ in 0..8 {
        rig.give(ability(&script))?;
    }
    let refused = rig.world.grant(
        rig.actor,
        &Rc::new(ability(&script)),
        GrantOptions::default(),
    );
    assert_eq!(refused, Err(GrantError::Capacity));
    assert_eq!(rig.world.abilities(rig.actor).count(), 8);
    Ok(())
}

/// Two worlds with the same history make the same numbers: a value of one is
/// still nothing in the other, and asking leaves the other as it was.
#[test]
fn a_handle_of_another_world_is_stale_here() -> Outcome {
    let (mut a, mut b) = (small()?, small()?);
    let (script_a, script_b) = (Script::waiting(), Script::waiting());
    let from_a = a.give(ability(&script_a))?;
    let from_b = b.give(ability(&script_b))?;
    assert_ne!(from_a, from_b, "same history, different world");
    assert!(b.world.ability(from_a).is_none());
    assert!(b.world.try_activate(from_a, Default::default()).is_err());
    assert!(
        b.world
            .remove_ability(from_a, RemovalPolicy::CancelImmediately)
            .is_err()
    );
    assert!(b.granted(from_b) && b.active(from_b) == 0);
    assert_eq!(script_b.steps.borrow().as_slice(), [Step::Granted]);
    assert!(a.granted(from_a));
    Ok(())
}

/// Counts how many instances it was asked to build.
fn counted(stateless: bool) -> (AbilityDefinition, Rc<Cell<u32>>) {
    let built = Rc::new(Cell::new(0));
    let count = Rc::clone(&built);
    let mut made = AbilityDefinition::new(Rc::new(move || {
        count.set(count.get() + 1);
        Some(Box::new(Counted { stateless }) as Box<dyn Ability>)
    }));
    made.instancing_policy = InstancingPolicy::PerExecution;
    (made, built)
}

struct Counted {
    stateless: bool,
}

impl Ability for Counted {
    fn is_stateless(&self) -> bool {
        self.stateless
    }

    fn activate(&self, _: &mut AbilityCx<'_>) -> Flow {
        Flow::Returned
    }
}

#[test]
fn an_ability_that_keeps_nothing_is_built_once_and_shared_by_its_grants() -> Outcome {
    let mut rig = small()?;
    let (definition, built) = counted(true);
    let definition = Rc::new(definition);
    for _ in 0..3 {
        let handle = rig
            .world
            .grant(rig.actor, &definition, GrantOptions::default())
            .map_err(|_| Fail::Missing)?;
        // Every instance has run before: a shared one has nothing to renew.
        for _ in 0..20 {
            rig.start(handle)?;
        }
        assert_eq!(
            rig.world
                .remove_ability(handle, RemovalPolicy::CancelImmediately),
            Ok(())
        );
    }
    assert_eq!(built.get(), 1);
    Ok(())
}

#[test]
fn an_ability_that_keeps_state_is_built_for_each_grant() -> Outcome {
    let mut rig = small()?;
    let (mut definition, built) = counted(false);
    definition.instancing_policy = InstancingPolicy::PerActor;
    let definition = Rc::new(definition);
    for _ in 0..3 {
        rig.world
            .grant(rig.actor, &definition, GrantOptions::default())
            .map_err(|_| Fail::Missing)?;
    }
    assert_eq!(built.get(), 3);
    Ok(())
}
