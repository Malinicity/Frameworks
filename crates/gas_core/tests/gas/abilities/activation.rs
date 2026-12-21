//! What lets an activation start, how it runs and how it ends.

use super::fixture::{Log, Script, Step, ability, small};
use crate::world::fixture::{Outcome, Rig, any_of};
use gas_core::identity::{AbilityHandle, EntityId};
use gas_core::signals::EventData;
use gas_core::tags::TagNotice;
use gas_core::world::{
    ActivationContext, ActivationError, InstancingPolicy, Listener, Notice, RemovalPolicy, World,
};
use std::rc::Rc;

fn refused(rig: &mut Rig, handle: AbilityHandle) -> Option<ActivationError> {
    rig.world
        .try_activate(handle, ActivationContext::default())
        .err()
}

#[test]
fn activation_refusals_match_table() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let script = Script::waiting();

    let mut blocked = ability(&script);
    blocked.activation_blocked = any_of(tags.stunned);
    let blocked = rig.give(blocked)?;
    let mut required = ability(&script);
    required.activation_required = any_of(tags.marked);
    let required = rig.give(required)?;
    let mut sourced = ability(&script);
    sourced.source_required = any_of(tags.marked);
    let sourced = rig.give(sourced)?;
    let plain = rig.give(ability(&script))?;

    rig.world.add_tag(rig.actor, tags.stunned);
    assert_eq!(
        refused(&mut rig, blocked),
        Some(ActivationError::BlockedTag)
    );
    assert_eq!(
        refused(&mut rig, required),
        Some(ActivationError::MissingTag)
    );
    let event = EventData::new(tags.burning);
    assert_eq!(
        rig.world
            .try_activate(sourced, ActivationContext::from_event(event))
            .err(),
        Some(ActivationError::MissingTag)
    );
    assert_eq!(refused(&mut rig, plain), None);
    assert_eq!(
        refused(&mut rig, plain),
        Some(ActivationError::AlreadyActive)
    );

    rig.world.block_abilities(rig.actor, &any_of(tags.marked));
    let mut marked = ability(&script);
    marked.ability_tags = vec![tags.marked];
    let marked = rig.give(marked)?;
    assert_eq!(
        refused(&mut rig, marked),
        Some(ActivationError::BlockedExternally)
    );
    rig.world.unblock_abilities(rig.actor, &any_of(tags.marked));
    assert_eq!(refused(&mut rig, marked), None);
    assert_eq!(
        rig.heard
            .count(|notice| matches!(notice, Notice::ActivationFailed { .. })),
        5
    );
    Ok(())
}

#[test]
fn end_order_matches_trace() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let script = Script::waiting();
    let mut definition = ability(&script);
    definition.activation_owned_tags = vec![tags.marked];
    let handle = rig.give(definition)?;
    let log = Rc::new(Log::default());
    rig.world.listen(rig.actor, log.clone());

    rig.start(handle)?;
    assert!(rig.has_tag(tags.marked));
    rig.world.end_ability(handle, false);
    assert!(!rig.has_tag(tags.marked));

    let order: Vec<&str> = log
        .0
        .borrow()
        .iter()
        .filter_map(|notice| match notice {
            Notice::Tag(TagNotice::Added(_)) => Some("added"),
            Notice::Tag(TagNotice::Removed(_)) => Some("removed"),
            Notice::AbilityActivated { .. } => Some("activated"),
            Notice::AbilityEnded {
                cancelled: true, ..
            } => Some("ended"),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["added", "activated", "removed", "ended"]);
    assert_eq!(script.told(Step::Ended(true)), 1);
    Ok(())
}

#[test]
fn end_is_not_revoke() -> Outcome {
    let mut rig = small()?;
    let script = Rc::new(Script::default());
    let handle = rig.give(ability(&script))?;
    rig.start(handle)?;
    rig.start(handle)?;
    assert!(rig.granted(handle));
    assert_eq!(rig.active(handle), 0);
    assert_eq!(script.told(Step::Ended(false)), 2);
    Ok(())
}

#[test]
fn an_ability_that_does_not_end_on_return_stays_until_it_is_ended() -> Outcome {
    let mut rig = small()?;
    let script = Rc::new(Script::default());
    let mut definition = ability(&script);
    definition.auto_end_on_activate_return = false;
    let handle = rig.give(definition)?;
    rig.start(handle)?;
    assert_eq!(rig.active(handle), 1);
    rig.world.end_ability(handle, true);
    assert_eq!(rig.active(handle), 0);
    Ok(())
}

#[test]
fn instancing_policies_match_table() -> Outcome {
    let mut rig = small()?;
    let shared = Script::waiting();
    let per_actor = rig.give(ability(&shared))?;
    rig.start(per_actor)?;
    assert!(rig.start(per_actor).is_err());
    rig.world.end_ability(per_actor, true);
    rig.start(per_actor)?;
    assert_eq!(shared.built.get(), 1);
    assert_eq!(shared.runs_seen.borrow().as_slice(), [1, 2]);

    for policy in [
        InstancingPolicy::PerExecution,
        InstancingPolicy::NonInstanced,
    ] {
        let script = Script::waiting();
        let mut definition = ability(&script);
        definition.instancing_policy = policy;
        let handle = rig.give(definition)?;
        rig.start(handle)?;
        rig.start(handle)?;
        assert_eq!(rig.active(handle), 2);
        assert_eq!(script.built.get(), 2);
        rig.world.end_ability(handle, true);
        assert_eq!(rig.active(handle), 0);
        assert_eq!(script.told(Step::Ended(false)), 2);
    }
    Ok(())
}

#[test]
fn renewed_instance_starts_fresh() -> Outcome {
    let mut rig = small()?;
    let script = Rc::new(Script::default());
    let mut definition = ability(&script);
    definition.instancing_policy = InstancingPolicy::PerExecution;
    let handle = rig.give(definition)?;
    for _ in 0..3 {
        rig.start(handle)?;
    }
    assert_eq!(script.runs_seen.borrow().as_slice(), [1, 1, 1]);
    assert_eq!(script.built.get(), 2);
    Ok(())
}

#[test]
fn instance_pool_exhaustion_refuses() -> Outcome {
    let mut rig = small()?;
    let script = Script::waiting();
    let mut definition = ability(&script);
    definition.instancing_policy = InstancingPolicy::PerExecution;
    let handle = rig.give(definition)?;
    rig.start(handle)?;
    rig.start(handle)?;
    assert_eq!(
        refused(&mut rig, handle),
        Some(ActivationError::CapacityExceeded)
    );
    assert_eq!(rig.active(handle), 2);
    Ok(())
}

#[test]
fn retrigger_restarts_active_instance() -> Outcome {
    let mut rig = small()?;
    let script = Script::waiting();
    let mut definition = ability(&script);
    definition.retrigger_while_active = true;
    let handle = rig.give(definition)?;
    let first = rig.start(handle)?;
    let second = rig.start(handle)?;
    assert_ne!(first, second);
    assert_eq!(rig.active(handle), 1);
    assert_eq!(script.told(Step::Ended(false)), 1);
    assert_eq!(script.told(Step::Activated), 2);
    Ok(())
}

#[test]
fn ability_removing_itself_in_activate_is_safe() -> Outcome {
    let mut rig = small()?;
    let script = Script::waiting();
    script.removes_itself.set(true);
    let handle = rig.give(ability(&script))?;
    rig.start(handle)?;
    assert!(!rig.granted(handle));
    assert_eq!(script.told(Step::Ended(true)), 1);
    assert_eq!(script.told(Step::Removed), 1);
    Ok(())
}

/// Takes the grant away while the world is still telling about its start.
struct Revoker;

impl Listener for Revoker {
    fn notify(&self, world: &mut World, _: EntityId, notice: &Notice) {
        if let Notice::AbilityActivated { handle, .. } = notice {
            // Already gone is as good as removed.
            let _already = world.remove_ability(*handle, RemovalPolicy::CancelImmediately);
        }
    }
}

#[test]
fn spec_is_reresolved_after_each_callback() -> Outcome {
    let mut rig = small()?;
    let script = Script::waiting();
    let handle = rig.give(ability(&script))?;
    rig.world.listen(rig.actor, Rc::new(Revoker));
    rig.start(handle)?;
    assert!(!rig.granted(handle));
    assert_eq!(script.told(Step::Activated), 0);
    assert_eq!(script.told(Step::Ended(true)), 1);
    Ok(())
}

/// An ability that asks for the target of its event pays nothing without one.
#[test]
fn an_ability_that_needs_a_target_is_refused_before_it_starts() -> Outcome {
    use gas_core::signals::EventData;
    let mut rig = small()?;
    let tags = rig.tags;
    let script = Script::waiting();
    let mut needy = ability(&script);
    needy.requires_event_target = true;
    let needy = rig.give(needy)?;
    let none = rig
        .world
        .try_activate(needy, ActivationContext::default());
    assert_eq!(none, Err(ActivationError::MissingTarget));
    // An event that names no target, or one that is gone, is the same.
    let event = EventData::new(tags.stunned);
    let no_target = rig
        .world
        .try_activate(needy, ActivationContext::from_event(event));
    assert_eq!(no_target, Err(ActivationError::MissingTarget));
    assert_eq!(script.told(Step::Activated), 0, "nothing started");
    // With a target that is there, it starts.
    let mut event = EventData::new(tags.stunned);
    event.target = Some(rig.actor);
    assert!(
        rig.world
            .try_activate(needy, ActivationContext::from_event(event))
            .is_ok()
    );
    Ok(())
}
