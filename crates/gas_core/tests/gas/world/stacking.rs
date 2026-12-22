//! Stacking, overflow and what survives an expiry.

use super::fixture::*;
use crate::attributes::fixture::{ATTACK, DEFENSE, HEALTH};
use gas_core::effects::{
    ApplicationStatus, Component, EffectLink, OnReapplication, RemovalReason, StackExpiration,
    StackingType,
};
use gas_core::world::{Limits, Notice};
use std::rc::Rc;

#[test]
fn without_stacking_each_application_stands_alone() -> Outcome {
    let mut rig = rig()?;
    let boost = Rc::new(infinite(vec![add(ATTACK, 5.0)]));
    rig.share(&boost);
    rig.share(&boost);
    assert_eq!(rig.count(), 2);
    assert_eq!(rig.current(ATTACK)?, 20.0);
    Ok(())
}

#[test]
fn a_stack_grows_to_its_limit_and_reports_each_count() -> Outcome {
    let mut rig = rig()?;
    let boost = Rc::new(stacked(infinite(vec![add(ATTACK, 5.0)]), 3));
    for _ in 0..5 {
        assert!(rig.share(&boost).is_ok());
    }
    assert_eq!(rig.count(), 1);
    assert_eq!(rig.current(ATTACK)?, 25.0);
    let counts: Vec<(u32, u32)> = rig
        .heard
        .0
        .borrow()
        .iter()
        .filter_map(|notice| match notice {
            Notice::StackChanged { before, after, .. } => Some((*before, *after)),
            _ => None,
        })
        .collect();
    assert_eq!(counts, vec![(1, 2), (2, 3)]);
    let refreshed = rig
        .heard
        .count(|notice| matches!(notice, Notice::EffectRefreshed(_)));
    assert_eq!(refreshed, 2);
    Ok(())
}

#[test]
fn a_stack_by_source_keeps_each_source_apart() -> Outcome {
    let mut rig = rig()?;
    let first = spawn(&mut rig.world)?;
    let second = spawn(&mut rig.world)?;
    let mut boost = stacked(infinite(vec![add(ATTACK, 5.0)]), 0);
    boost.stacking.kind = StackingType::AggregateBySource;
    let boost = Rc::new(boost);
    for source in [first, first, second] {
        rig.world.apply(rig.actor, Some(source), &boost, 1.0);
    }
    let counts: Vec<u32> = rig
        .world
        .effects(rig.actor)
        .iter()
        .map(|active| active.stack_count())
        .collect();
    assert_eq!(counts, vec![2, 1]);
    assert_eq!(rig.current(ATTACK)?, 25.0);
    Ok(())
}

#[test]
fn a_denied_overflow_applies_the_overflow_effects_once() -> Outcome {
    let mut rig = rig()?;
    let mut boost = stacked(infinite(vec![add(ATTACK, 5.0)]), 1);
    boost.stacking.deny_overflow = true;
    boost.stacking.overflow = vec![EffectLink::Owned(Rc::new(instant(vec![add(DEFENSE, 1.0)])))];
    let boost = Rc::new(boost);
    rig.share(&boost);
    let denied = rig.share(&boost);
    assert_eq!(denied.status, ApplicationStatus::StackOverflowDenied);
    assert_eq!(rig.base(DEFENSE)?, 6.0);
    assert_eq!(rig.current(ATTACK)?, 15.0);
    let overflowed = rig
        .heard
        .count(|notice| matches!(notice, Notice::StackOverflowed(_)));
    assert_eq!(overflowed, 1);
    Ok(())
}

#[test]
fn clearing_on_overflow_removes_the_whole_stack() -> Outcome {
    let mut rig = rig()?;
    let mut boost = stacked(infinite(vec![add(ATTACK, 5.0)]), 2);
    boost.stacking.clear_on_overflow = true;
    let boost = Rc::new(boost);
    for _ in 0..3 {
        rig.share(&boost);
    }
    assert_eq!(rig.count(), 0);
    assert_eq!(rig.current(ATTACK)?, 10.0);
    let overflow = rig.heard.count(|notice| {
        matches!(
            notice,
            Notice::EffectRemoved {
                reason: RemovalReason::StackOverflow,
                ..
            }
        )
    });
    assert_eq!(overflow, 1);
    Ok(())
}

#[test]
fn a_stack_scales_its_modifiers_only_when_asked() -> Outcome {
    let mut rig = rig()?;
    let mut plain = stacked(infinite(vec![add(ATTACK, 5.0)]), 0);
    plain.stacking.factor_in_stack_count = false;
    let plain = Rc::new(plain);
    rig.share(&plain);
    rig.share(&plain);
    assert_eq!(rig.current(ATTACK)?, 15.0);
    Ok(())
}

#[test]
fn reapplying_restarts_the_clock_only_when_the_policy_says_so() -> Outcome {
    for (refresh, left) in [
        (OnReapplication::Never, 1.0),
        (OnReapplication::Restart, 3.0),
    ] {
        let mut rig = rig()?;
        let mut boost = stacked(lasting(vec![add(ATTACK, 5.0)], 3.0), 0);
        boost.stacking.duration_refresh = refresh;
        let boost = Rc::new(boost);
        let handle = rig.share(&boost).handle.ok_or(Fail::Missing)?;
        rig.tick(2.0);
        rig.share(&boost);
        let active = rig.world.effect(handle).ok_or(Fail::Missing)?;
        assert_eq!(active.time_remaining(), left);
    }
    Ok(())
}

#[test]
fn expiry_follows_the_stack_policy() -> Outcome {
    let cases = [
        (StackExpiration::ClearEntireStack, 0, 10.0),
        (
            StackExpiration::RemoveSingleStackAndRefreshDuration,
            1,
            20.0,
        ),
        (StackExpiration::RefreshDuration, 1, 25.0),
    ];
    for (expiration, survivors, attack) in cases {
        let mut rig = rig()?;
        let mut boost = stacked(lasting(vec![add(ATTACK, 5.0)], 1.0), 0);
        boost.stacking.expiration = expiration;
        let boost = Rc::new(boost);
        for _ in 0..3 {
            rig.share(&boost);
        }
        rig.tick(1.0);
        assert_eq!(rig.count(), survivors);
        assert_eq!(rig.current(ATTACK)?, attack);
    }
    Ok(())
}

#[test]
fn removing_one_stack_keeps_the_tag_until_the_last() -> Outcome {
    let mut rig = rig()?;
    let mut boost = stacked(infinite(vec![add(ATTACK, 5.0)]), 0);
    boost
        .components
        .push(Component::TargetTags(vec![rig.tags.marked]));
    let boost = Rc::new(boost);
    let handle = rig.share(&boost).handle.ok_or(Fail::Missing)?;
    rig.share(&boost);
    let held = rig.world.tags(rig.actor).ok_or(Fail::Missing)?;
    assert_eq!(held.count_exact(rig.tags.marked), 1);
    assert_eq!(rig.world.remove_effect(handle, Some(1)), Ok(()));
    assert_eq!(rig.current(ATTACK)?, 15.0);
    assert!(rig.has_tag(rig.tags.marked));
    assert_eq!(rig.world.remove_effect(handle, Some(1)), Ok(()));
    assert!(!rig.has_tag(rig.tags.marked));
    assert_eq!(rig.count(), 0);
    Ok(())
}

#[test]
fn a_long_sequence_of_stacking_does_not_drift() -> Outcome {
    let mut rig = rig()?;
    let boost = Rc::new(stacked(infinite(vec![add(HEALTH, -0.1)]), 0));
    let handle = rig.share(&boost).handle.ok_or(Fail::Missing)?;
    for _ in 0..50 {
        rig.share(&boost);
        assert_eq!(rig.world.remove_effect(handle, Some(1)), Ok(()));
    }
    assert!(close(rig.current(HEALTH)?, 99.9));
    assert_eq!(rig.world.remove_effect(handle, None), Ok(()));
    assert_eq!(rig.current(HEALTH)?, 100.0);
    Ok(())
}

/// The places left under the modifier limit are those a walk of the effects would count, as a
/// stack changes how many it holds and as effects leave.
#[test]
fn the_modifier_room_follows_a_stack_a_removal_and_a_reset() -> Outcome {
    let mut rig = rig()?;
    let limit = usize::from(Limits::default().modifiers);
    let held = |rig: &Rig| -> usize {
        let effects = rig.world.effects(rig.actor).iter();
        effects.map(|one| one.contributions().len()).sum()
    };
    let taken = |rig: &Rig| -> Option<usize> {
        let room = rig.world.room(rig.actor)?;
        Some(limit - room.modifiers)
    };
    let mut guarded = add(DEFENSE, 1.0);
    guarded.target_requirements = any_of(rig.tags.marked);
    let boost = Rc::new(stacked(infinite(vec![add(ATTACK, 5.0), guarded]), 3));
    let stack = rig.share(&boost).handle.ok_or(Fail::Missing)?;
    let plain = rig.hold(infinite(vec![add(ATTACK, 1.0)]))?;
    assert_eq!((taken(&rig), held(&rig)), (Some(2), 2));
    rig.world.add_tag(rig.actor, rig.tags.marked);
    rig.share(&boost);
    assert_eq!((taken(&rig), held(&rig)), (Some(3), 3));
    assert_eq!(rig.world.remove_effect(plain, None), Ok(()));
    assert_eq!((taken(&rig), held(&rig)), (Some(2), 2));
    assert_eq!(rig.world.remove_effect(stack, None), Ok(()));
    assert_eq!(taken(&rig), Some(0));
    rig.share(&boost);
    assert!(rig.world.reset(rig.actor).is_ok());
    assert_eq!(taken(&rig), Some(0));
    Ok(())
}
