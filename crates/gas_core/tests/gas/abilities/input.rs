//! Presses and releases, by slot and by action.

use super::fixture::{Script, Step, ability, small};
use crate::world::fixture::Outcome;
use gas_core::world::{ActivationPolicy, GrantOptions, InstancingPolicy, Notice};
use std::rc::Rc;

fn slot(input: u32) -> GrantOptions {
    GrantOptions {
        input_id: Some(input),
        ..GrantOptions::default()
    }
}

#[test]
fn input_hooks_and_defaults_match_table() -> Outcome {
    let mut rig = small()?;
    let script = Script::waiting();
    let handle = rig.give_with(ability(&script), slot(1))?;
    rig.world.press(rig.actor, 2);
    assert_eq!(script.told(Step::Pressed), 0);
    rig.world.press(rig.actor, 1);
    rig.world.press(rig.actor, 1);
    assert_eq!(rig.world.held_inputs(rig.actor), [2, 1]);
    assert_eq!(script.told(Step::Activated), 1);
    assert_eq!(script.told(Step::ActivePressed), 1);
    rig.world.release(rig.actor, 1);
    rig.world.release(rig.actor, 2);
    rig.world.release(rig.actor, 7);
    assert_eq!(script.told(Step::ActiveReleased), 1);
    assert!(rig.world.held_inputs(rig.actor).is_empty());
    assert_eq!(rig.active(handle), 1);

    rig.world.end_ability(handle, true);
    rig.world.release(rig.actor, 1);
    assert_eq!(script.told(Step::ActiveReleased), 1);
    Ok(())
}

#[test]
fn while_input_active_starts_on_press_and_ends_on_release() -> Outcome {
    let mut rig = small()?;
    let script = Script::waiting();
    let mut definition = ability(&script);
    definition.activation_policy = ActivationPolicy::WhileInputActive;
    let handle = rig.give_with(definition, slot(3))?;
    rig.world.press(rig.actor, 3);
    assert_eq!(rig.active(handle), 1);
    rig.world.release(rig.actor, 3);
    assert_eq!(rig.active(handle), 0);
    assert_eq!(script.told(Step::Ended(false)), 1);
    Ok(())
}

#[test]
fn a_press_starts_one_more_execution_and_reaches_the_running_ones() -> Outcome {
    let mut rig = small()?;
    let script = Script::waiting();
    let mut definition = ability(&script);
    definition.instancing_policy = InstancingPolicy::PerExecution;
    definition.input_action = Some(Rc::from("fire"));
    let handle = rig.give(definition)?;
    rig.world.press_action(rig.actor, "fire");
    rig.world.press_action(rig.actor, "fire");
    assert_eq!(rig.active(handle), 2);
    assert_eq!(script.told(Step::ActivePressed), 1);
    rig.world.release_action(rig.actor, "fire");
    assert_eq!(script.told(Step::ActiveReleased), 2);
    Ok(())
}

/// As Unreal does, and as GAS_Engine's guide says: a press on an idle ability
/// tries to start it, whatever its instancing.
#[test]
fn a_press_starts_an_idle_non_instanced_ability_and_reaches_it_while_it_runs() -> Outcome {
    let mut rig = small()?;
    let script = Script::waiting();
    let mut definition = ability(&script);
    definition.instancing_policy = InstancingPolicy::NonInstanced;
    let handle = rig.give_with(definition, slot(2))?;
    rig.world.press(rig.actor, 2);
    assert_eq!(rig.active(handle), 1);
    assert_eq!(script.told(Step::ActivePressed), 0);
    rig.world.press(rig.actor, 2);
    assert_eq!(rig.active(handle), 1);
    assert_eq!(script.told(Step::ActivePressed), 1);
    Ok(())
}

#[test]
fn a_slot_is_rebound_and_cleared() -> Outcome {
    let mut rig = small()?;
    let script = Rc::new(Script::default());
    let first = rig.give_with(ability(&script), slot(1))?;
    let second = rig.give(ability(&script))?;
    assert!(rig.world.bind_ability_input(second, 1, true));
    assert_eq!(
        rig.world.ability(first).and_then(|held| held.input_id),
        None
    );
    assert_eq!(
        rig.heard
            .count(|notice| matches!(notice, Notice::AbilitySpecChanged(_))),
        1
    );
    assert_eq!(rig.world.clear_abilities_with_input(rig.actor, 1), 1);
    assert!(!rig.granted(second));
    assert!(rig.granted(first));
    Ok(())
}
