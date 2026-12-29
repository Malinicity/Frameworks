//! Picking effects out by what they are, and asking about their time.

use super::fixture::*;
use crate::attributes::fixture::{ATTACK, DEFENSE};
use gas_core::effects::{Actor, Component, EffectQuery};
use gas_core::identity::EffectHandle;
use std::rc::Rc;

fn tagged(
    mut made: gas_core::effects::EffectDefinition,
    component: Component,
) -> gas_core::effects::EffectDefinition {
    made.components.push(component);
    made
}

#[test]
fn a_query_picks_by_tags_attribute_and_source() -> Outcome {
    let mut rig = rig()?;
    let (burning, marked) = (rig.tags.burning, rig.tags.marked);
    let source = spawn(&mut rig.world)?;
    let boost = Rc::new(tagged(
        infinite(vec![add(ATTACK, 5.0)]),
        Component::AssetTags(vec![burning]),
    ));
    let guard = Rc::new(tagged(
        infinite(vec![add(DEFENSE, 1.0)]),
        Component::TargetTags(vec![marked]),
    ));
    let first = rig.world.apply(rig.actor, Some(source), &boost, 1.0);
    let second = rig.share(&guard);
    let (first, second) = (
        first.handle.ok_or(Fail::Missing)?,
        second.handle.ok_or(Fail::Missing)?,
    );
    let picked = |query: EffectQuery, rig: &Rig| -> Vec<EffectHandle> {
        let mut found = [first; 4];
        let count = rig.world.query(rig.actor, &query, &mut found);
        found.into_iter().take(count).collect()
    };
    let all = EffectQuery::default();
    assert_eq!(picked(all, &rig), [first, second]);
    let asset = EffectQuery {
        asset_tags: any_of(burning),
        ..EffectQuery::default()
    };
    assert_eq!(picked(asset, &rig), [first]);
    let granted = EffectQuery {
        granted_tags: any_of(marked),
        ..EffectQuery::default()
    };
    assert_eq!(picked(granted, &rig), [second]);
    let attribute = EffectQuery {
        modified_attribute: Some(DEFENSE),
        ..EffectQuery::default()
    };
    assert_eq!(picked(attribute, &rig), [second]);
    let sent = EffectQuery {
        source: Some(Actor::Entity(source)),
        ..EffectQuery::default()
    };
    assert_eq!(picked(sent, &rig), [first]);
    let mut none = [];
    assert_eq!(
        rig.world
            .query(rig.actor, &EffectQuery::default(), &mut none),
        2
    );
    Ok(())
}

#[test]
fn effects_are_removed_by_tag_source_or_query() -> Outcome {
    let mut rig = rig()?;
    let (burning, marked) = (rig.tags.burning, rig.tags.marked);
    let source = spawn(&mut rig.world)?;
    let burn = Rc::new(tagged(
        infinite(vec![add(ATTACK, 5.0)]),
        Component::TargetTags(vec![marked]),
    ));
    rig.share(&burn);
    rig.world.apply(rig.actor, Some(source), &burn, 1.0);
    rig.hold(tagged(
        infinite(vec![add(DEFENSE, 1.0)]),
        Component::AssetTags(vec![burning]),
    ))?;
    assert_eq!(
        rig.world
            .remove_effects_from_source(rig.actor, Actor::Entity(source)),
        1
    );
    assert_eq!(rig.world.remove_effects_with_tag(rig.actor, marked), 1);
    let query = EffectQuery {
        asset_tags: any_of(burning),
        ..EffectQuery::default()
    };
    assert_eq!(rig.world.remove_matching(rig.actor, &query), 1);
    assert_eq!(rig.count(), 0);
    assert_eq!(rig.current(ATTACK)?, 10.0);
    Ok(())
}

#[test]
fn a_granted_tag_reports_the_longest_time_left() -> Outcome {
    let mut rig = rig()?;
    let marked = rig.tags.marked;
    let granting = Component::TargetTags(vec![marked]);
    rig.hold(tagged(lasting(Vec::new(), 2.0), granting.clone()))?;
    rig.hold(tagged(lasting(Vec::new(), 5.0), granting.clone()))?;
    rig.hold(tagged(turns(Vec::new(), 3), granting.clone()))?;
    rig.tick(1.0);
    assert_eq!(rig.world.tag_duration_remaining(rig.actor, marked), 4.0);
    assert_eq!(rig.world.tag_turns_remaining(rig.actor, marked), 3);
    rig.hold(tagged(infinite(Vec::new()), granting))?;
    assert_eq!(
        rig.world.tag_duration_remaining(rig.actor, marked),
        f64::INFINITY
    );
    Ok(())
}

#[test]
fn the_time_left_is_asked_by_a_family_of_tags_and_by_definition() -> Outcome {
    let mut rig = rig()?;
    let (burning, stunned) = (rig.tags.burning, rig.tags.stunned);
    let family = rig.world.table().find("State").ok_or(Fail::Missing)?;
    let short = Rc::new(tagged(
        lasting(Vec::new(), 2.0),
        Component::TargetTags(vec![burning]),
    ));
    let long = Rc::new(tagged(
        lasting(Vec::new(), 5.0),
        Component::TargetTags(vec![stunned]),
    ));
    let held = rig.world.apply(rig.actor, None, &short, 1.0);
    assert!(held.handle.is_some());
    rig.tick(0.5);
    assert_eq!(rig.world.effect_duration_remaining(rig.actor, &short), 1.5);
    assert_eq!(rig.world.effect_duration_remaining(rig.actor, &long), 0.0);
    rig.share(&long);
    assert_eq!(
        rig.world.tag_family_duration_remaining(rig.actor, family),
        5.0
    );
    assert_eq!(rig.world.tag_duration_remaining(rig.actor, family), 0.0);
    assert_eq!(
        rig.world.tag_family_duration_remaining(rig.actor, burning),
        1.5
    );
    let endless = Rc::new(infinite(Vec::new()));
    rig.share(&endless);
    assert_eq!(
        rig.world.effect_duration_remaining(rig.actor, &endless),
        f64::INFINITY
    );
    Ok(())
}
