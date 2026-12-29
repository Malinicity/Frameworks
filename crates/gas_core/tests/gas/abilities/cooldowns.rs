//! Shortening and clearing a running cooldown, leaving its whole length as it was.

use super::fixture::{Script, ability, small};
use crate::world::fixture::{Fail, Outcome, Rig, lasting, turns};
use gas_core::effects::{Component, EffectDefinition, StackExpiration, Stacking, StackingType};
use gas_core::identity::AbilityHandle;
use gas_core::tags::TagId;
use gas_core::world::{AbilityDefinition, CommitStatus, CooldownCut, Notice};
use std::rc::Rc;

fn cooling(mut made: EffectDefinition, tag: TagId) -> Rc<EffectDefinition> {
    made.components = vec![Component::TargetTags(vec![tag])];
    Rc::new(made)
}

fn cooled(effect: Rc<EffectDefinition>) -> AbilityDefinition {
    let mut made = ability(&Script::waiting());
    made.cooldown_effect = Some(effect);
    made
}

/// Give the ability and leave it on cooldown.
fn spent(rig: &mut Rig, definition: AbilityDefinition) -> Result<AbilityHandle, Fail> {
    let handle = rig.give(definition)?;
    rig.start(handle)?;
    assert_eq!(
        rig.world.commit_ability(handle).status,
        CommitStatus::Success
    );
    rig.world.end_ability(handle, false);
    Ok(handle)
}

fn seconds(rig: &Rig, handle: AbilityHandle) -> (f64, f64) {
    let state = rig.world.cooldown(handle);
    (state.seconds_remaining, state.duration)
}

fn counted(rig: &Rig, handle: AbilityHandle) -> (u32, u32) {
    let state = rig.world.cooldown(handle);
    (state.turns_remaining, state.turns)
}

#[test]
fn a_cut_shortens_the_time_left_and_keeps_the_duration() -> Outcome {
    let mut rig = small()?;
    let tag = rig.tags.marked;
    let handle = spent(&mut rig, cooled(cooling(lasting(Vec::new(), 8.0), tag)))?;
    rig.tick(2.0);
    let told = rig.heard.0.borrow().len();
    assert_eq!(
        rig.world.reduce_cooldown(handle, CooldownCut::Seconds(3.0)),
        1
    );
    assert_eq!(seconds(&rig, handle), (3.0, 8.0));
    assert!(rig.heard.0.borrow().iter().skip(told).any(|notice| {
        matches!(notice, Notice::TimeChanged { remaining, .. } if *remaining == 3.0)
    }));
    // The effect is the same one: it ends after what is left of it.
    rig.tick(2.5);
    assert!(rig.world.cooldown(handle).active);
    rig.tick(0.5);
    assert!(!rig.world.cooldown(handle).active);
    Ok(())
}

#[test]
fn a_cut_past_the_end_lifts_the_cooldown_at_once() -> Outcome {
    let mut rig = small()?;
    let tag = rig.tags.marked;
    let handle = spent(&mut rig, cooled(cooling(lasting(Vec::new(), 8.0), tag)))?;
    assert_eq!(
        rig.world
            .reduce_cooldown(handle, CooldownCut::Seconds(20.0)),
        1
    );
    assert!(!rig.world.cooldown(handle).active);
    assert!(!rig.has_tag(tag));
    assert_eq!(rig.count(), 0);
    rig.start(handle)?;
    Ok(())
}

#[test]
fn a_cut_of_nothing_or_of_the_other_unit_changes_nothing() -> Outcome {
    let mut rig = small()?;
    let tag = rig.tags.marked;
    let handle = spent(&mut rig, cooled(cooling(lasting(Vec::new(), 8.0), tag)))?;
    for cut in [
        CooldownCut::Seconds(0.0),
        CooldownCut::Seconds(-1.0),
        CooldownCut::Seconds(f64::NAN),
        CooldownCut::Seconds(f64::INFINITY),
        CooldownCut::Turns(0),
        CooldownCut::Turns(1),
    ] {
        assert_eq!(rig.world.reduce_cooldown(handle, cut), 0, "{cut:?}");
    }
    assert_eq!(seconds(&rig, handle), (8.0, 8.0));
    Ok(())
}

#[test]
fn a_cooldown_in_turns_is_cut_in_turns() -> Outcome {
    let mut rig = small()?;
    let tag = rig.tags.marked;
    let handle = spent(&mut rig, cooled(cooling(turns(Vec::new(), 3), tag)))?;
    let told = rig.heard.0.borrow().len();
    assert_eq!(
        rig.world.reduce_cooldown(handle, CooldownCut::Seconds(1.0)),
        0
    );
    assert_eq!(rig.world.reduce_cooldown(handle, CooldownCut::Turns(1)), 1);
    assert_eq!(counted(&rig, handle), (2, 3));
    assert_eq!(rig.world.reduce_cooldown(handle, CooldownCut::Turns(5)), 1);
    assert!(!rig.world.cooldown(handle).active);
    rig.start(handle)?;
    // A count of turns has no seconds left to announce.
    assert!(
        !rig.heard
            .0
            .borrow()
            .iter()
            .skip(told)
            .any(|notice| matches!(notice, Notice::TimeChanged { .. }))
    );
    Ok(())
}

#[test]
fn a_reset_takes_every_cooldown_of_the_ability_and_nothing_else() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let other = rig.hold(lasting(Vec::new(), 30.0))?;
    let mut definition = cooled(cooling(lasting(Vec::new(), 8.0), tags.marked));
    definition.shared_cooldown_effects = vec![cooling(turns(Vec::new(), 2), tags.burning)];
    let handle = spent(&mut rig, definition)?;
    assert_eq!(rig.world.reset_cooldown(handle), 2);
    assert!(!rig.world.cooldown(handle).active);
    assert!(rig.world.effect(other).is_some());
    assert_eq!(rig.world.reset_cooldown(handle), 0);

    // An ability with no cooldown tags has nothing to reset.
    let free = rig.give(ability(&Script::waiting()))?;
    assert_eq!(rig.world.reset_cooldown(free), 0);
    assert_eq!(
        rig.world.reduce_cooldown(free, CooldownCut::Seconds(5.0)),
        0
    );
    assert_eq!(rig.count(), 1);
    Ok(())
}

#[test]
fn abilities_that_share_a_cooldown_tag_are_cut_together() -> Outcome {
    let mut rig = small()?;
    let tag = rig.tags.marked;
    let shared = cooling(lasting(Vec::new(), 6.0), tag);
    let first = rig.give(cooled(Rc::clone(&shared)))?;
    let second = rig.give(cooled(shared))?;
    rig.start(first)?;
    assert_eq!(
        rig.world.commit_ability(first).status,
        CommitStatus::Success
    );
    rig.world.end_ability(first, false);
    assert_eq!(
        rig.world.reduce_cooldown(second, CooldownCut::Seconds(4.0)),
        1
    );
    assert_eq!(seconds(&rig, first), (2.0, 6.0));
    assert_eq!(rig.world.reset_cooldown(second), 1);
    rig.start(first)?;
    Ok(())
}

#[test]
fn a_cut_to_the_end_expires_a_stack_as_the_clock_would() -> Outcome {
    let mut rig = small()?;
    let tag = rig.tags.marked;
    let mut charges = lasting(Vec::new(), 4.0);
    charges.stacking = Stacking {
        kind: StackingType::AggregateByTarget,
        limit: 2,
        expiration: StackExpiration::RemoveSingleStackAndRefreshDuration,
        ..Stacking::default()
    };
    let charges = cooling(charges, tag);
    let handle = spent(&mut rig, cooled(Rc::clone(&charges)))?;
    // A second stack of the same cooldown.
    let again = rig.world.apply(rig.actor, Some(rig.actor), &charges, 1.0);
    assert!(again.is_ok(), "{:?}", again.status);
    assert_eq!(rig.count(), 1);
    assert_eq!(
        rig.world.reduce_cooldown(handle, CooldownCut::Seconds(4.0)),
        1
    );
    assert_eq!(seconds(&rig, handle), (4.0, 4.0));
    assert_eq!(
        rig.world.reduce_cooldown(handle, CooldownCut::Seconds(4.0)),
        1
    );
    assert!(!rig.world.cooldown(handle).active);
    Ok(())
}
