//! Instant, lasting, periodic and turn based effects.

use super::fixture::*;
use crate::attributes::fixture::{ATTACK, HEALTH};
use gas_core::effects::{PeriodInhibition, RemovalReason};
use gas_core::world::{Limits, Notice};

fn draining() -> Result<Rig, Fail> {
    let mut rig = rig()?;
    rig.set_base(HEALTH, 50.0)?;
    Ok(rig)
}

#[test]
fn an_instant_effect_changes_the_base_and_keeps_nothing() -> Outcome {
    let mut rig = draining()?;
    let applied = rig.apply(instant(vec![add(HEALTH, -5.0)]));
    assert!(applied.is_ok());
    assert!(applied.handle.is_none());
    assert_eq!(rig.base(HEALTH)?, 45.0);
    assert_eq!(rig.count(), 0);
    Ok(())
}

#[test]
fn a_lasting_effect_contributes_and_restores() -> Outcome {
    let mut rig = rig()?;
    rig.hold(lasting(vec![add(ATTACK, 5.0)], 2.0))?;
    assert_eq!(rig.current(ATTACK)?, 15.0);
    assert_eq!(rig.base(ATTACK)?, 10.0);
    rig.tick(1.0);
    assert_eq!(rig.current(ATTACK)?, 15.0);
    rig.tick(1.0);
    assert_eq!(rig.count(), 0);
    assert_eq!(rig.current(ATTACK)?, 10.0);
    let ended = rig.heard.count(|notice| {
        matches!(
            notice,
            Notice::EffectRemoved {
                reason: RemovalReason::NaturalExpiration,
                ..
            }
        )
    });
    assert_eq!(ended, 1);
    Ok(())
}

#[test]
fn a_long_frame_pays_every_tick_it_owes() -> Outcome {
    let mut rig = draining()?;
    let handle = rig.hold(periodic(vec![add(HEALTH, -1.0)], 1.0))?;
    rig.tick(0.4);
    assert_eq!(rig.base(HEALTH)?, 50.0);
    rig.tick(2.8);
    assert_eq!(rig.base(HEALTH)?, 47.0);
    assert_eq!(rig.current(HEALTH)?, 47.0);
    let elapsed = rig.world.effect(handle).ok_or(Fail::Missing)?;
    assert!(close(elapsed.elapsed(), 3.2));
    Ok(())
}

#[test]
fn many_small_frames_do_not_drift() -> Outcome {
    let mut rig = rig()?;
    rig.hold(periodic(vec![add(HEALTH, -1.0)], 1.0))?;
    for _ in 0..100 {
        rig.tick(0.1);
    }
    assert!(close(rig.base(HEALTH)?, 90.0));
    Ok(())
}

#[test]
fn a_delta_that_is_negative_or_not_a_number_is_refused() -> Outcome {
    let mut rig = draining()?;
    rig.hold(periodic(vec![add(HEALTH, -1.0)], 1.0))?;
    assert!(!rig.tick(-5.0));
    assert!(!rig.tick(f64::INFINITY));
    assert!(!rig.tick(f64::NAN));
    assert!(rig.tick(0.0));
    assert_eq!(rig.base(HEALTH)?, 50.0);
    Ok(())
}

#[test]
fn a_periodic_effect_holds_no_contribution_and_keeps_its_ticks() -> Outcome {
    let mut rig = draining()?;
    let mut drain = periodic(vec![add(HEALTH, -2.0)], 1.0);
    drain.execute_on_application = true;
    let handle = rig.hold(drain)?;
    assert_eq!(rig.base(HEALTH)?, 48.0);
    let contributions = rig
        .world
        .attributes(rig.actor)
        .ok_or(Fail::Missing)?
        .contribution_count();
    assert_eq!(contributions, 0);
    assert_eq!(rig.world.remove_effect(handle, None), Ok(()));
    assert_eq!(rig.base(HEALTH)?, 48.0);
    Ok(())
}

#[test]
fn turns_are_spent_by_the_game_and_not_by_frames() -> Outcome {
    let mut rig = rig()?;
    let handle = rig.hold(turns(vec![add(ATTACK, 5.0)], 3))?;
    for _ in 0..100 {
        rig.tick(1.0);
    }
    assert_eq!(rig.count(), 1);
    rig.world.advance_turns(rig.actor, 1);
    let left = rig.world.effect(handle).ok_or(Fail::Missing)?;
    assert_eq!(left.turns_remaining(), 2);
    rig.world.advance_turns(rig.actor, 2);
    assert_eq!(rig.count(), 0);
    assert_eq!(rig.current(ATTACK)?, 10.0);
    Ok(())
}

#[test]
fn a_turn_based_periodic_ticks_once_per_turn() -> Outcome {
    let mut rig = draining()?;
    let mut drain = turns(vec![add(HEALTH, -3.0)], 2);
    drain.period = 1.0;
    rig.hold(drain)?;
    rig.world.advance_turns(rig.actor, 2);
    assert_eq!(rig.base(HEALTH)?, 44.0);
    assert_eq!(rig.count(), 0);
    Ok(())
}

#[test]
fn one_update_pays_a_bounded_number_of_ticks_and_owes_the_rest() -> Outcome {
    let mut rig = rig()?;
    rig.hold(periodic(vec![add(ATTACK, 1.0)], 0.01))?;
    rig.tick(2.0);
    assert_eq!(rig.base(ATTACK)?, 74.0);
    assert_eq!(rig.world.tick_debt(rig.actor), (64, 136));
    let behind = rig
        .heard
        .count(|notice| matches!(notice, Notice::TickBacklog { .. }));
    assert_eq!(behind, 1);
    rig.tick(0.0);
    rig.tick(0.0);
    rig.tick(0.0);
    assert_eq!(rig.base(ATTACK)?, 210.0);
    Ok(())
}

#[test]
fn what_one_clock_owes_reserves_nothing_in_the_frames_of_another() -> Outcome {
    let mut rig = rig()?;
    // Four effects that tick fast ask for all one entity may take.
    let quick = std::rc::Rc::new(periodic(vec![add(ATTACK, 1.0)], 0.001));
    let hurry = |world: &mut gas_core::world::World, entity, frame| {
        for _ in 0..4 {
            world.apply(entity, None, &quick, 1.0);
        }
        world.advance(entity, 1.0, Some(frame));
    };
    for _ in 0..4 {
        let entity = spawn(&mut rig.world)?;
        hurry(&mut rig.world, entity, 1 << 63);
    }
    hurry(&mut rig.world, rig.actor, 1);
    assert_eq!(rig.world.tick_debt(rig.actor).0, 256);
    Ok(())
}

#[test]
fn updates_of_one_frame_share_its_budget() -> Outcome {
    let mut rig = rig()?;
    let mut others = vec![rig.actor];
    for _ in 0..5 {
        others.push(spawn(&mut rig.world)?);
    }
    let quick = std::rc::Rc::new(periodic(vec![add(ATTACK, 1.0)], 0.001));
    for &entity in &others {
        for _ in 0..4 {
            rig.world.apply(entity, None, &quick, 1.0);
        }
    }
    let paid: u32 = others
        .iter()
        .map(|&entity| {
            rig.world.advance(entity, 1.0, Some(1));
            rig.world.tick_debt(entity).0
        })
        .sum();
    assert_eq!(paid, 1024);
    Ok(())
}

#[test]
fn a_full_effect_capacity_refuses_without_partial_state() -> Outcome {
    let mut rig = rig_with(Limits {
        effects: 1,
        ..Limits::default()
    })?;
    rig.hold(infinite(vec![add(ATTACK, 5.0)]))?;
    let mut tagged = infinite(vec![add(ATTACK, 5.0)]);
    tagged
        .components
        .push(gas_core::effects::Component::TargetTags(vec![
            rig.tags.marked,
        ]));
    let refused = rig.apply(tagged);
    assert_eq!(
        refused.status,
        gas_core::effects::ApplicationStatus::CapacityExceeded
    );
    assert_eq!(rig.count(), 1);
    assert_eq!(rig.current(ATTACK)?, 15.0);
    assert!(!rig.has_tag(rig.tags.marked));
    Ok(())
}

#[test]
fn uninhibiting_runs_the_tick_when_the_policy_asks() -> Outcome {
    let mut rig = draining()?;
    let mut drain = periodic(vec![add(HEALTH, -1.0)], 10.0);
    drain.period_inhibition = PeriodInhibition::ExecuteImmediatelyOnUninhibit;
    drain
        .components
        .push(gas_core::effects::Component::Requirements {
            application: Default::default(),
            ongoing: none_of(rig.tags.stunned),
            removal: Default::default(),
        });
    rig.hold(drain)?;
    // As in the original, the first attachment counts as one.
    assert_eq!(rig.base(HEALTH)?, 49.0);
    rig.world.add_tag(rig.actor, rig.tags.stunned);
    assert_eq!(rig.base(HEALTH)?, 49.0);
    rig.world.remove_tag(rig.actor, rig.tags.stunned);
    assert_eq!(rig.base(HEALTH)?, 48.0);
    Ok(())
}
