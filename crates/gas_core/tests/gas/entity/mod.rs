//! An entity as a whole: what it tells, resetting it and letting it go.

use crate::abilities::{Log, Script, Step, ability, small};
use crate::attributes::fixture::ATTACK;
use crate::world::fixture::{Outcome, add, any_of, infinite, spawn};
use gas_core::effects::Actor;
use gas_core::identity::EntityId;
use gas_core::tags::Match;
use gas_core::world::{ActorInfo, Listener, Notice, World};
use std::rc::Rc;

fn kind(notice: &Notice) -> Option<&'static str> {
    match notice {
        Notice::EffectAdded(_) => Some("added"),
        Notice::EffectRemoved { .. } => Some("removed"),
        Notice::AbilityGranted(_) => Some("granted"),
        Notice::AbilityActivated { .. } => Some("activated"),
        Notice::AbilityEnded { .. } => Some("ended"),
        _ => None,
    }
}

#[test]
fn notices_arrive_in_original_order() -> Outcome {
    let mut rig = small()?;
    let log = Rc::new(Log::default());
    rig.world.listen(rig.actor, log.clone());
    let script = Script::waiting();
    let handle = rig.give(ability(&script))?;
    rig.start(handle)?;
    rig.hold(infinite(Vec::new()))?;
    assert_eq!(rig.world.reset(rig.actor), Ok(()));
    let heard: Vec<&str> = log.0.borrow().iter().filter_map(kind).collect();
    assert_eq!(heard, ["granted", "activated", "added", "ended", "removed"]);
    Ok(())
}

#[test]
fn reset_is_reusable() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let script = Script::waiting();
    let handle = rig.give(ability(&script))?;
    rig.start(handle)?;
    rig.world.add_tag(rig.actor, tags.marked);
    let before = rig.current(ATTACK)?;
    rig.hold(infinite(vec![add(ATTACK, 5.0)]))?;

    assert_eq!(rig.world.reset(rig.actor), Ok(()));
    assert!(!rig.has_tag(tags.marked));
    assert_eq!(rig.count(), 0);
    assert_eq!(rig.world.abilities(rig.actor).count(), 0);
    assert_eq!(rig.current(ATTACK)?, before);
    assert_eq!(script.told(Step::Ended(true)), 1);

    let again = rig.give(ability(&script))?;
    rig.start(again)?;
    assert_eq!(rig.active(again), 1);
    Ok(())
}

#[test]
fn dispose_is_terminal() -> Outcome {
    let mut rig = small()?;
    let script = Script::waiting();
    let handle = rig.give(ability(&script))?;
    assert_eq!(rig.world.dispose(rig.actor), Ok(()));
    assert!(rig.world.dispose(rig.actor).is_err());
    assert!(rig.world.reset(rig.actor).is_err());
    assert!(rig.world.reading(rig.actor).is_none());
    assert!(rig.start(handle).is_err());
    assert!(!rig.granted(handle));
    assert_eq!(script.told(Step::Removed), 1);
    Ok(())
}

/// Disposes the entity the first time it hears an effect arrive.
struct Leaver;

impl Listener for Leaver {
    fn notify(&self, world: &mut World, entity: EntityId, notice: &Notice) {
        if let Notice::EffectAdded(_) = notice {
            // A second notice finds it gone, which is all that is asked.
            let _gone = world.dispose(entity);
        }
    }
}

#[test]
fn dispose_during_notice_is_safe() -> Outcome {
    let mut rig = small()?;
    let script = Script::waiting();
    rig.give(ability(&script))?;
    rig.world.listen(rig.actor, Rc::new(Leaver));
    rig.apply(infinite(vec![add(ATTACK, 5.0)]));
    assert!(rig.world.reading(rig.actor).is_none());
    assert_eq!(script.told(Step::Removed), 1);
    Ok(())
}

#[test]
fn rebinding_avatar_keeps_grants() -> Outcome {
    let mut rig = small()?;
    let script = Script::waiting();
    let handle = rig.give(ability(&script))?;
    let body = Actor::Object(11);
    let info = ActorInfo::new(Some(Actor::Object(10)), Some(body), None);
    assert_eq!(rig.world.bind_actor(rig.actor, info), Ok(()));
    assert_eq!(rig.world.bind_actor(rig.actor, info), Ok(()));
    assert!(rig.granted(handle));
    assert_eq!(script.told(Step::AvatarChanged), 1);
    assert_eq!(rig.world.effect_target(rig.actor), body);
    assert_eq!(
        rig.heard
            .count(|notice| matches!(notice, Notice::ActorInfoChanged { .. })),
        1
    );
    Ok(())
}

#[test]
fn two_entities_do_not_share_state() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let other = spawn(&mut rig.world)?;
    let script = Script::waiting();
    let handle = rig.give(ability(&script))?;
    rig.start(handle)?;
    rig.world.add_tag(rig.actor, tags.marked);
    rig.world.block_abilities(rig.actor, &any_of(tags.burning));
    assert_eq!(rig.world.abilities(other).count(), 0);
    let held = rig.world.reading(other).map(|reading| {
        (
            reading.effects.len(),
            reading.tags.has(tags.marked, Match::Exact),
        )
    });
    assert_eq!(held, Some((0, false)));
    assert_eq!(rig.world.dispose(other), Ok(()));
    assert_eq!(rig.active(handle), 1);
    Ok(())
}

#[test]
fn a_tag_count_is_set_and_cleared_out_loud() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    assert!(rig.world.set_tag_count(rig.actor, tags.marked, 3));
    assert!(rig.world.set_tag_count(rig.actor, tags.marked, 1));
    assert!(rig.world.set_tag_count(rig.actor, tags.marked, 3));
    let count = |rig: &crate::world::fixture::Rig| {
        rig.world
            .tags(rig.actor)
            .map(|held| held.count_exact(tags.marked))
    };
    assert_eq!(count(&rig), Some(3));
    rig.world.clear_tag(rig.actor, tags.marked);
    assert_eq!(count(&rig), Some(0));
    assert_eq!(
        rig.heard
            .count(|notice| matches!(notice, Notice::Tag(gas_core::tags::TagNotice::Removed(_)))),
        1
    );
    assert_eq!(rig.world.add_base(rig.actor, ATTACK, -4.0), Ok(()));
    assert_eq!(rig.current(ATTACK)?, 6.0);
    Ok(())
}
