//! Aiming: the hits, who they reach, and what each one receives.

use crate::abilities::{Script, ability, small};
use crate::attributes::fixture::HEALTH;
use crate::world::fixture::{Fail, Outcome, Rig, add, any_of, instant, spawn};
use gas_core::effects::Actor;
use gas_core::identity::EntityId;
use gas_core::signals::{Place, TargetData, TargetHit};
use gas_core::tags::TagChange;
use gas_core::targeting::{
    Confirmation, ProviderState, TargetFilter, TargetProvider, TargetReport,
};
use gas_core::world::Notice;
use std::rc::Rc;

fn second(rig: &mut Rig) -> Result<EntityId, Fail> {
    spawn(&mut rig.world)
}

fn space(x: f32) -> Place {
    Place::Space {
        position: [x, 0.0, 0.0],
        normal: [0.0, 1.0, 0.0],
    }
}

/// Two colliders of one entity, one of another, a body with no entity and a
/// bare place.
fn aim(first: EntityId, other: EntityId) -> TargetData {
    let mut data = TargetData::new();
    data.push(TargetHit::body(10, Some(first)).at(space(1.0)));
    data.push(TargetHit::body(11, Some(first)));
    data.push(TargetHit::body(12, Some(other)).at(space(2.0)));
    data.push(TargetHit::body(13, None));
    data.push(TargetHit::place(space(3.0)));
    data
}

fn health(rig: &Rig, entity: EntityId) -> Result<f64, Fail> {
    rig.world
        .attributes(entity)
        .and_then(|held| held.current(HEALTH))
        .ok_or(Fail::Missing)
}

#[test]
fn hits_keep_their_colliders_and_copies_tell_one_target_only() -> Outcome {
    let mut rig = small()?;
    let other = second(&mut rig)?;
    let mut data = aim(rig.actor, other);
    assert_eq!(data.hits().len(), 5);
    assert_eq!(data.colliders().count(), 4);
    assert!(data.has_targets());
    assert!(data.has_locations());
    let only = data.only(Actor::Object(12));
    assert_eq!(only.hits().len(), 1);
    assert_eq!(only.colliders().count(), 1);
    assert_eq!(
        data.first_hit_for(Actor::Object(10))
            .and_then(|hit| hit.place),
        Some(space(1.0))
    );
    data.remove(Actor::Object(12));
    assert_eq!(data.colliders().count(), 3);
    assert_eq!(data.first_hit_for(Actor::Object(12)), None);
    data.clear();
    assert!(!data.has_targets() && !data.has_locations());
    Ok(())
}

#[test]
fn every_entity_is_reached_once_and_the_report_says_the_rest() -> Outcome {
    let mut rig = small()?;
    let source = rig.actor;
    let first = second(&mut rig)?;
    let other = second(&mut rig)?;
    let hurt = Rc::new(instant(vec![add(HEALTH, -10.0)]));
    let before = health(&rig, first)?;
    let spec = rig.world.make_spec(Some(source), &hurt, 1.0);
    let mut report = TargetReport::default();
    rig.world
        .apply_to_targets(source, &spec, &aim(first, other), &mut report);
    assert_eq!(report.attempted, 4);
    assert_eq!(report.applied_count(), 2);
    assert!(report.rejected.is_empty());
    assert_eq!(report.missing, [Actor::Object(13)]);
    assert!(!report.no_targets());
    assert_eq!(health(&rig, first)?, before - 10.0);
    assert_eq!(health(&rig, other)?, before - 10.0);
    // A place with nobody on it reaches nobody.
    let mut nobody = TargetData::new();
    nobody.push(TargetHit::place(space(0.0)));
    rig.world
        .apply_to_targets(source, &spec, &nobody, &mut report);
    assert!(report.no_targets());
    assert_eq!(report.applied_count(), 0);
    Ok(())
}

#[test]
fn each_target_gets_its_own_copy_of_the_aim() -> Outcome {
    let mut rig = small()?;
    let source = rig.actor;
    let first = second(&mut rig)?;
    let other = second(&mut rig)?;
    let hurt = Rc::new(instant(vec![add(HEALTH, -1.0)]));
    let spec = rig.world.make_spec(Some(source), &hurt, 1.0);
    let mut report = TargetReport::default();
    rig.world
        .apply_to_targets(source, &spec, &aim(first, other), &mut report);
    assert!(spec.aimed.is_none());
    let sent: Vec<usize> = rig
        .heard
        .0
        .borrow()
        .iter()
        .filter_map(|notice| match notice {
            Notice::AppliedToTarget { spec, .. } => {
                spec.aimed.as_ref().map(|data| data.hits().len())
            }
            _ => None,
        })
        .collect();
    // The first collider's hit, then the other's.
    assert_eq!(sent, [1, 1]);
    Ok(())
}

#[test]
fn an_ability_aims_and_respects_its_target_tags() -> Outcome {
    let mut rig = small()?;
    let friend = second(&mut rig)?;
    let foe = second(&mut rig)?;
    let mut made = ability(&Script::waiting());
    made.target_blocked = any_of(rig.tags.marked);
    let handle = rig.give(made)?;
    assert_eq!(rig.world.add_tag(friend, rig.tags.marked), TagChange::Added);
    let run = rig.start(handle)?;
    let hurt = Rc::new(instant(vec![add(HEALTH, -10.0)]));
    let mut data = TargetData::new();
    data.push(TargetHit::on(friend));
    data.push(TargetHit::on(foe));
    let mut report = TargetReport::default();
    rig.world
        .aim_ability(handle, Some(run), &hurt, &data, &mut report);
    assert_eq!(report.rejected, [friend]);
    assert_eq!(report.applied_count(), 1);
    Ok(())
}

#[test]
fn the_filter_reads_tags_and_leaves_the_source_out() -> Outcome {
    let mut rig = small()?;
    let source = rig.actor;
    let other = second(&mut rig)?;
    assert_eq!(rig.world.add_tag(other, rig.tags.burning), TagChange::Added);
    let mut filter = TargetFilter::default();
    assert!(!filter.accepts(&rig.world, Some(source), Some(source), &[]));
    assert!(filter.accepts(&rig.world, Some(source), Some(other), &[]));
    assert!(!filter.accepts(&rig.world, Some(source), None, &[]));
    // A body that is no entity can speak for itself.
    assert!(filter.accepts(&rig.world, Some(source), None, &[rig.tags.marked]));
    filter.required.push(rig.tags.burning);
    assert!(filter.accepts(&rig.world, Some(source), Some(other), &[]));
    filter.blocked.push(rig.tags.marked);
    assert!(!filter.accepts(&rig.world, Some(source), Some(other), &[rig.tags.marked]));
    filter.exclude_source = false;
    assert!(!filter.accepts(&rig.world, Some(source), Some(source), &[]));
    Ok(())
}

#[test]
fn a_provider_confirms_by_its_mode() -> Outcome {
    let mut rig = small()?;
    let other = second(&mut rig)?;
    let mut seen = TargetData::new();
    seen.push(TargetHit::on(other));

    let mut quick = TargetProvider::new(Confirmation::Instant);
    assert!(quick.preview(seen.clone()).is_none(), "not begun yet");
    quick.begin();
    assert!(quick.preview(TargetData::new()).is_none());
    assert!(quick.is_choosing());
    assert_eq!(quick.preview(seen.clone()), Some(seen.clone()));
    assert_eq!(quick.state(), ProviderState::Confirmed);

    let mut asked = TargetProvider::new(Confirmation::UserConfirmed);
    asked.begin();
    assert!(asked.preview(seen.clone()).is_none());
    assert_eq!(asked.confirm(), Some(seen.clone()));
    assert_eq!(asked.confirm(), None);
    assert!(!asked.cancel());

    let mut many = TargetProvider::new(Confirmation::CustomMulti);
    many.begin();
    many.preview(seen.clone());
    assert_eq!(many.confirm(), Some(seen.clone()));
    assert!(many.is_choosing());
    assert!(many.previewed().hits().is_empty());
    assert!(many.cancel());
    assert!(!many.cancel());
    many.begin();
    assert_eq!(many.state(), ProviderState::Cancelled);
    Ok(())
}
