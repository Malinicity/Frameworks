//! What a debugger reads of an entity and the logs of what happened to it.

use crate::abilities::tasks::{Waits, waiter};
use crate::abilities::{Script, ability, small};
use crate::attributes::fixture::{HEALTH, MANA};
use crate::world::fixture::{Fail, Outcome, any_of};
use gas_core::observe::{AttributeHistory, ScopeRow};
use gas_core::world::{
    ActivationContext, ActivationError, GrantOptions, InstancingPolicy, RemovalPolicy, Wait,
};
use std::rc::Rc;

#[test]
fn each_run_reads_back_as_its_scope_until_it_ends() -> Outcome {
    let mut rig = small()?;
    let waits = Waits::of(vec![Wait::Delay(1.0), Wait::External]);
    let handle = rig.give(waiter(&waits))?;
    assert_eq!(rig.world.activation_scopes(handle).count(), 0);

    let activation = rig.start(handle)?;
    let started: Vec<ScopeRow> = rig.world.activation_scopes(handle).collect();
    let unpaid = ScopeRow {
        handle,
        activation,
        committed: false,
        tasks: 2,
    };
    assert_eq!(started, [unpaid]);

    rig.world.commit_ability(handle);
    let paid: Vec<ScopeRow> = rig.world.activation_scopes(handle).collect();
    let committed = ScopeRow {
        committed: true,
        ..unpaid
    };
    assert_eq!(paid, [committed]);

    rig.world.end_ability(handle, true);
    assert_eq!(rig.world.activation_scopes(handle).count(), 0);
    assert_eq!(started, [unpaid]);
    Ok(())
}

#[test]
fn a_grant_keeps_its_last_activation_answer_though_nobody_watches() -> Outcome {
    let mut rig = small()?;
    let mut blocked = ability(&Script::waiting());
    blocked.activation_blocked = any_of(rig.tags.stunned);
    let handle = rig.give(blocked)?;
    let other = rig.give(ability(&Script::waiting()))?;
    assert_eq!(rig.world.last_activation(handle), None);

    rig.world.add_tag(rig.actor, rig.tags.stunned);
    let refused = rig.world.try_activate(handle, ActivationContext::default());
    assert_eq!(refused, Err(ActivationError::BlockedTag));
    assert_eq!(
        rig.world.last_activation(handle),
        Some(Err(ActivationError::BlockedTag))
    );
    assert_eq!(rig.world.last_activation(other), None);

    rig.world.remove_tag(rig.actor, rig.tags.stunned);
    // Asking is not trying.
    assert_eq!(rig.world.can_activate(handle), Ok(()));
    assert_eq!(
        rig.world.last_activation(handle),
        Some(Err(ActivationError::BlockedTag))
    );
    let activation = rig.start(handle)?;
    assert_eq!(rig.world.last_activation(handle), Some(Ok(activation)));
    rig.world.end_ability(handle, true);
    assert_eq!(rig.world.last_activation(handle), Some(Ok(activation)));
    Ok(())
}

#[test]
fn a_start_with_no_free_instance_is_the_last_answer() -> Outcome {
    let mut rig = small()?;
    let mut definition = ability(&Script::waiting());
    definition.instancing_policy = InstancingPolicy::PerExecution;
    let handle = rig.give(definition)?;
    rig.start(handle)?;
    rig.start(handle)?;
    let refused = rig.world.try_activate(handle, ActivationContext::default());
    assert_eq!(refused, Err(ActivationError::CapacityExceeded));
    assert_eq!(
        rig.world.last_activation(handle),
        Some(Err(ActivationError::CapacityExceeded))
    );
    Ok(())
}

#[test]
fn an_ability_granted_again_starts_with_no_answer() -> Outcome {
    let mut rig = small()?;
    let definition = Rc::new(ability(&Script::waiting()));
    let options = GrantOptions::default();
    let handle = rig
        .world
        .grant(rig.actor, &definition, options.clone())
        .map_err(|_| Fail::Missing)?;
    rig.start(handle)?;
    rig.world
        .remove_ability(handle, RemovalPolicy::CancelImmediately)
        .map_err(|_| Fail::Missing)?;
    assert_eq!(rig.world.last_activation(handle), None);
    let again = rig
        .world
        .grant(rig.actor, &definition, options)
        .map_err(|_| Fail::Missing)?;
    assert_eq!(rig.world.last_activation(again), None);
    Ok(())
}

#[test]
fn an_entity_reads_back_as_it_stands() -> Outcome {
    let mut rig = small()?;
    let handle = rig.give(ability(&Script::waiting()))?;
    let seen = rig.world.observe(rig.actor).ok_or(Fail::Missing)?;
    let mana = seen.attributes.iter().find(|row| row.id == MANA);
    assert_eq!(mana.map(|row| (row.base, row.current)), Some((50.0, 50.0)));
    assert_eq!(seen.abilities.len(), 1);
    assert_eq!(seen.abilities[0].handle, handle);
    assert!(!seen.abilities[0].is_running());
    rig.start(handle)?;
    let seen = rig.world.observe(rig.actor).ok_or(Fail::Missing)?;
    assert!(seen.abilities[0].is_running());
    Ok(())
}

#[test]
fn history_keeps_the_newest_changes_and_counts_the_dropped() -> Outcome {
    let mut rig = small()?;
    let (history, listener) =
        AttributeHistory::watch(&mut rig.world, rig.actor, 2).ok_or(Fail::Missing)?;
    for amount in [1.0, 2.0, 3.0] {
        rig.set_base(HEALTH, amount)?;
    }
    assert_eq!((history.len(), history.recorded()), (2, 3));
    let recent = history.recent(0);
    assert_eq!(recent[0].to, 3.0);
    assert_eq!(recent[1].to, 2.0);
    assert_eq!(recent[0].ordinal, 2);
    assert!(history.recent_for(MANA).is_empty());
    assert!(rig.world.unlisten(rig.actor, listener));
    rig.set_base(HEALTH, 9.0)?;
    assert_eq!(history.recorded(), 3);
    Ok(())
}
