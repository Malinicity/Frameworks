//! Inhibition, immunity, purges, chains and what listeners may do.

use super::fixture::*;
use crate::attributes::fixture::{ATTACK, DEFENSE, HEALTH, MAX_HEALTH};
use gas_core::effects::{
    AdditionalEffects, ApplicationStatus, Component, Conditional, DurationPolicy, EffectDefinition,
    EffectLink, EffectQuery, EvaluationStatus, InhibitionFilter,
};
use gas_core::identity::{DefinitionId, EffectHandle, EntityId};
use gas_core::tags::TagQuery;
use gas_core::world::{Listener, Notice, World};
use std::cell::Cell;
use std::rc::Rc;

fn requiring(mut made: EffectDefinition, ongoing: TagQuery, removal: TagQuery) -> EffectDefinition {
    made.components.push(Component::Requirements {
        application: TagQuery::default(),
        ongoing,
        removal,
    });
    made
}

#[test]
fn an_unmet_ongoing_requirement_holds_back_tags_and_numbers() -> Outcome {
    let mut rig = rig()?;
    let (stunned, marked) = (rig.tags.stunned, rig.tags.marked);
    let mut boost = requiring(
        lasting(vec![add(ATTACK, 5.0)], 5.0),
        none_of(stunned),
        TagQuery::default(),
    );
    boost.components.push(Component::TargetTags(vec![marked]));
    let handle = rig.hold(boost)?;
    rig.world.add_tag(rig.actor, stunned);
    assert_eq!(rig.current(ATTACK)?, 10.0);
    assert!(!rig.has_tag(marked));
    rig.tick(2.0);
    rig.world.remove_tag(rig.actor, stunned);
    assert_eq!(rig.current(ATTACK)?, 15.0);
    assert!(rig.has_tag(marked));
    let active = rig.world.effect(handle).ok_or(Fail::Missing)?;
    assert_eq!(active.time_remaining(), 3.0);
    let changes = rig
        .heard
        .count(|notice| matches!(notice, Notice::InhibitionChanged { .. }));
    assert_eq!(changes, 2);
    let added = rig
        .heard
        .count(|notice| matches!(notice, Notice::EffectAdded(_)));
    assert_eq!(added, 1);
    Ok(())
}

#[test]
fn an_effect_may_start_inhibited_and_be_queried_that_way() -> Outcome {
    let mut rig = rig()?;
    let stunned = rig.tags.stunned;
    rig.world.add_tag(rig.actor, stunned);
    let handle = rig.hold(requiring(
        infinite(vec![add(ATTACK, 5.0)]),
        none_of(stunned),
        TagQuery::default(),
    ))?;
    assert_eq!(rig.current(ATTACK)?, 10.0);
    let query = EffectQuery {
        inhibition: InhibitionFilter::InhibitedOnly,
        ..EffectQuery::default()
    };
    let mut found = [handle; 2];
    assert_eq!(rig.world.query(rig.actor, &query, &mut found), 1);
    Ok(())
}

#[test]
fn a_removal_requirement_removes_and_refuses() -> Outcome {
    let mut rig = rig()?;
    let stunned = rig.tags.stunned;
    let boost = Rc::new(requiring(
        infinite(vec![add(ATTACK, 5.0)]),
        TagQuery::default(),
        any_of(stunned),
    ));
    assert!(rig.share(&boost).is_ok());
    rig.world.add_tag(rig.actor, stunned);
    assert_eq!(rig.count(), 0);
    assert_eq!(
        rig.share(&boost).status,
        ApplicationStatus::ComponentRejected
    );
    Ok(())
}

#[test]
fn a_requirement_that_undoes_itself_settles_inhibited() -> Outcome {
    let mut rig = rig()?;
    let marked = rig.tags.marked;
    let mut flicker = requiring(infinite(Vec::new()), none_of(marked), TagQuery::default());
    flicker.components.push(Component::TargetTags(vec![marked]));
    let handle = rig.hold(flicker)?;
    let active = rig.world.effect(handle).ok_or(Fail::Missing)?;
    assert!(active.inhibited());
    assert!(!rig.has_tag(marked));
    let cycles = rig
        .heard
        .count(|notice| matches!(notice, Notice::RequirementCycle(_)));
    assert_eq!(cycles, 1);
    Ok(())
}

#[test]
fn immunity_blocks_and_reports() -> Outcome {
    let mut rig = rig()?;
    let burning = rig.tags.burning;
    let mut ward = infinite(Vec::new());
    ward.components.push(Component::Immunity(EffectQuery {
        asset_tags: any_of(burning),
        ..EffectQuery::default()
    }));
    rig.hold(ward)?;
    let mut burn = instant(vec![add(HEALTH, -10.0)]);
    burn.components.push(Component::AssetTags(vec![burning]));
    assert_eq!(rig.apply(burn).status, ApplicationStatus::Immune);
    assert_eq!(rig.base(HEALTH)?, 100.0);
    let finished = rig.heard.count(|notice| {
        matches!(
            notice,
            Notice::ApplicationFinished(result) if result.status == ApplicationStatus::Immune
        )
    });
    assert_eq!(finished, 1);
    Ok(())
}

#[test]
fn a_purge_is_undone_when_the_application_fails() -> Outcome {
    let mut rig = rig()?;
    let burning = rig.tags.burning;
    let mut burn = infinite(vec![add(ATTACK, 5.0)]);
    burn.components.push(Component::TargetTags(vec![burning]));
    let held = rig.hold(burn)?;
    let mut cure = instant(vec![gas_core::effects::Modifier {
        operation: gas_core::attributes::ModifierOp::Divide,
        ..add(HEALTH, 0.0)
    }]);
    cure.components.push(Component::RemoveOther(EffectQuery {
        granted_tags: any_of(burning),
        ..EffectQuery::default()
    }));
    let failed = rig.apply(cure);
    assert!(matches!(
        failed.status,
        ApplicationStatus::EvaluationFailed(refusal)
            if refusal.status == EvaluationStatus::DivisionByZero
    ));
    assert!(rig.world.effect(held).is_some());
    assert_eq!(rig.current(ATTACK)?, 15.0);
    assert!(rig.has_tag(burning));
    let removed = rig
        .heard
        .count(|notice| matches!(notice, Notice::EffectRemoved { .. }));
    assert_eq!(removed, 0);
    Ok(())
}

#[test]
fn a_chain_that_applies_itself_is_bounded() -> Outcome {
    let mut rig = rig()?;
    let id = DefinitionId::from_path("echo").ok_or(Fail::Missing)?;
    let mut echo = EffectDefinition::new(DurationPolicy::Instant);
    echo.id = Some(id);
    echo.modifiers = vec![add(MAX_HEALTH, 1.0)];
    echo.components
        .push(Component::Additional(AdditionalEffects {
            on_application: vec![Conditional {
                effect: EffectLink::Named(id),
                target_query: TagQuery::default(),
                source_query: TagQuery::default(),
            }],
            ..AdditionalEffects::default()
        }));
    let echo = Rc::new(echo);
    rig.world.define(echo.clone());
    assert!(rig.share(&echo).is_ok());
    assert_eq!(rig.base(MAX_HEALTH)?, 133.0);
    let stopped = rig.heard.count(|notice| {
        matches!(
            notice,
            Notice::ApplicationFinished(result)
                if result.status == ApplicationStatus::ChainDepthExceeded
        )
    });
    assert_eq!(stopped, 1);
    Ok(())
}

#[test]
fn a_spec_keeps_its_own_values_and_the_definition_is_shared() -> Outcome {
    let mut rig = rig()?;
    let other = spawn(&mut rig.world)?;
    let boost = Rc::new(infinite(vec![add(ATTACK, 5.0)]));
    let mut first = rig.world.make_spec(None, &boost, 1.0);
    let mut second = first.clone();
    assert!(second.override_magnitude(0, 30.0));
    rig.world.apply_spec(rig.actor, &mut first);
    rig.world.apply_spec(other, &mut second);
    assert_eq!(rig.current(ATTACK)?, 15.0);
    let held = rig.world.attributes(other).ok_or(Fail::Missing)?;
    assert_eq!(held.current(ATTACK), Some(40.0));
    Ok(())
}

/// Removes an effect the moment it is announced.
struct Remover(Cell<bool>);

impl Listener for Remover {
    fn notify(&self, world: &mut World, _: EntityId, notice: &Notice) {
        if let Notice::EffectAdded(handle) = notice
            && !self.0.replace(true)
        {
            let gone: EffectHandle = *handle;
            assert_eq!(world.remove_effect(gone, None), Ok(()));
        }
    }
}

#[test]
fn a_listener_may_remove_the_effect_being_announced() -> Outcome {
    let mut rig = rig()?;
    rig.world
        .listen(rig.actor, Rc::new(Remover(Cell::new(false))));
    let mut boost = infinite(vec![add(ATTACK, 5.0)]);
    boost.event_tags = vec![rig.tags.marked];
    assert!(rig.apply(boost).is_ok());
    assert_eq!(rig.count(), 0);
    assert_eq!(rig.current(ATTACK)?, 10.0);
    let events = rig
        .heard
        .count(|notice| matches!(notice, Notice::GameplayEvent(_)));
    assert_eq!(events, 0);
    Ok(())
}

/// Applies the same effect again while hearing of it.
struct Echo(Cell<bool>, Rc<EffectDefinition>);

impl Listener for Echo {
    fn notify(&self, world: &mut World, entity: EntityId, notice: &Notice) {
        if matches!(notice, Notice::EffectAdded(_)) && !self.0.replace(true) {
            assert!(world.apply(entity, None, &self.1, 1.0).is_ok());
        }
    }
}

#[test]
fn a_listener_may_apply_again_while_hearing_a_notice() -> Outcome {
    let mut rig = rig()?;
    let mut boost = infinite(vec![add(DEFENSE, 1.0)]);
    boost
        .components
        .push(Component::TargetTags(vec![rig.tags.marked]));
    let boost = Rc::new(boost);
    rig.world
        .listen(rig.actor, Rc::new(Echo(Cell::new(false), boost.clone())));
    assert!(rig.share(&boost).is_ok());
    assert_eq!(rig.count(), 2);
    assert_eq!(rig.current(DEFENSE)?, 7.0);
    let held = rig.world.tags(rig.actor).ok_or(Fail::Missing)?;
    assert_eq!(held.count_exact(rig.tags.marked), 2);
    Ok(())
}

/// The original files effects under the tags their requirements name and, for one tag that
/// moved, reads the tag's own file before the files of the tags above it
/// (`test_overlapping_requirement_buckets_keep_first_encounter_order`). What a mutation deferred
/// is walked in the order of application instead.
#[test]
fn one_tag_that_moves_is_judged_nearest_name_first_and_deferred_ones_as_applied() -> Outcome {
    let mut rig = rig()?;
    let marked = rig.tags.marked;
    let above = rig.world.table().find("State").ok_or(Fail::Missing)?;
    let older = rig.hold(requiring(
        infinite(Vec::new()),
        any_of(above),
        TagQuery::default(),
    ))?;
    let newer = rig.hold(requiring(
        infinite(Vec::new()),
        any_of(marked),
        TagQuery::default(),
    ))?;
    let told = |rig: &Rig| -> Vec<EffectHandle> {
        rig.heard
            .0
            .borrow()
            .iter()
            .filter_map(|notice| match notice {
                Notice::InhibitionChanged { handle, .. } => Some(*handle),
                _ => None,
            })
            .collect()
    };
    rig.heard.0.borrow_mut().clear();
    rig.world.add_tag(rig.actor, marked);
    assert_eq!(told(&rig), [newer, older]);
    // The same tag granted by an effect is judged once the grant is complete.
    rig.world.remove_tag(rig.actor, marked);
    rig.heard.0.borrow_mut().clear();
    let mut grant = infinite(Vec::new());
    grant.components.push(Component::TargetTags(vec![marked]));
    let grant = rig.hold(grant)?;
    assert_eq!(told(&rig), [older, newer]);
    assert!(rig.world.effect(grant).is_some());
    Ok(())
}

#[test]
fn cleanup_takes_everything_off() -> Outcome {
    let mut rig = rig()?;
    let marked = rig.tags.marked;
    let mut boost = infinite(vec![add(ATTACK, 5.0)]);
    boost.components.push(Component::TargetTags(vec![marked]));
    rig.hold(boost)?;
    rig.hold(periodic(vec![add(HEALTH, -1.0)], 1.0))?;
    assert!(rig.world.reset(rig.actor).is_ok());
    assert_eq!(rig.count(), 0);
    assert_eq!(rig.current(ATTACK)?, 10.0);
    assert!(!rig.has_tag(marked));
    assert!(rig.world.dispose(rig.actor).is_ok());
    assert!(!rig.world.contains(rig.actor));
    Ok(())
}

#[test]
fn what_is_found_by_position_still_is_after_an_earlier_effect_leaves() -> Outcome {
    let mut rig = rig()?;
    let (burning, marked) = (rig.tags.burning, rig.tags.marked);
    // Two plain effects first, so that what follows is not at the start of the list.
    let first = rig.hold(infinite(Vec::new()))?;
    let second = rig.hold(infinite(Vec::new()))?;
    let mut ward = infinite(Vec::new());
    ward.components.push(Component::Immunity(EffectQuery {
        asset_tags: any_of(burning),
        ..EffectQuery::default()
    }));
    let ward = rig.hold(ward)?;
    let mut needy = requiring(infinite(Vec::new()), any_of(marked), TagQuery::default());
    needy.components.push(Component::TargetTags(vec![burning]));
    let needy = rig.hold(needy)?;
    assert!(rig.world.effect(needy).ok_or(Fail::Missing)?.inhibited());
    // Leaving from the front moves every position by one.
    rig.world
        .remove_effect(first, None)
        .map_err(|_| Fail::Missing)?;
    rig.world
        .remove_effect(second, None)
        .map_err(|_| Fail::Missing)?;
    let mut burn = instant(vec![add(HEALTH, -10.0)]);
    burn.components.push(Component::AssetTags(vec![burning]));
    assert_eq!(rig.apply(burn.clone()).status, ApplicationStatus::Immune);
    // The one that waits for a tag answers when the tag comes.
    rig.world.add_tag(rig.actor, marked);
    assert!(!rig.world.effect(needy).ok_or(Fail::Missing)?.inhibited());
    // And when the ward is gone the same blow lands.
    rig.world
        .remove_effect(ward, None)
        .map_err(|_| Fail::Missing)?;
    assert_ne!(rig.apply(burn).status, ApplicationStatus::Immune);
    assert_eq!(rig.base(HEALTH)?, 90.0);
    Ok(())
}
