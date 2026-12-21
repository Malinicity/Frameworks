//! Abilities that start by themselves: on grant, on a passive condition, on a
//! tag and on an event.

use super::fixture::{Script, Step, ability, small};
use crate::world::fixture::{Outcome, any_of, none_of};
use gas_core::signals::EventData;
use gas_core::world::{ActivationPolicy, EventTrigger, Notice, TriggerSource};
use std::rc::Rc;

#[test]
fn passive_and_trigger_policies() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let granted = Rc::new(Script::default());
    let mut on_granted = ability(&granted);
    on_granted.activation_policy = ActivationPolicy::OnGranted;
    rig.give(on_granted)?;
    assert_eq!(granted.told(Step::Activated), 1);

    let passive = Script::waiting();
    let mut definition = ability(&passive);
    definition.activation_policy = ActivationPolicy::Passive;
    definition.activation_required = any_of(tags.marked);
    definition.activation_blocked = any_of(tags.stunned);
    let handle = rig.give(definition)?;
    assert_eq!(rig.active(handle), 0);
    rig.world.add_tag(rig.actor, tags.marked);
    assert_eq!(rig.active(handle), 1);
    rig.world.add_tag(rig.actor, tags.stunned);
    assert_eq!(rig.active(handle), 0);
    rig.world.remove_tag(rig.actor, tags.stunned);
    assert_eq!(rig.active(handle), 1);
    assert_eq!(passive.told(Step::Activated), 2);
    Ok(())
}

#[test]
fn a_passive_that_ends_at_once_is_tried_once_per_change() -> Outcome {
    let mut rig = small()?;
    let script = Rc::new(Script::default());
    let mut definition = ability(&script);
    definition.activation_policy = ActivationPolicy::Passive;
    definition.activation_required = none_of(rig.tags.stunned);
    rig.give(definition)?;
    assert_eq!(script.told(Step::Activated), 1);
    Ok(())
}

#[test]
fn tag_triggers_follow_the_edge_and_the_level() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let edge = Script::waiting();
    let mut definition = ability(&edge);
    definition.triggers = vec![EventTrigger {
        source: TriggerSource::OwnedTagAdded,
        query: any_of(tags.marked),
    }];
    let edged = rig.give(definition)?;
    let level = Script::waiting();
    let mut definition = ability(&level);
    definition.triggers = vec![EventTrigger {
        source: TriggerSource::OwnedTagPresent,
        query: any_of(tags.marked),
    }];
    let levelled = rig.give(definition)?;

    rig.world.add_tag(rig.actor, tags.marked);
    assert_eq!((rig.active(edged), rig.active(levelled)), (1, 1));
    rig.world.remove_tag(rig.actor, tags.marked);
    assert_eq!((rig.active(edged), rig.active(levelled)), (1, 0));

    rig.world.add_tag(rig.actor, tags.marked);
    let late = Script::waiting();
    let mut definition = ability(&late);
    definition.triggers = vec![EventTrigger {
        source: TriggerSource::OwnedTagPresent,
        query: any_of(tags.marked),
    }];
    let late_handle = rig.give(definition)?;
    assert_eq!(rig.active(late_handle), 1);
    Ok(())
}

#[test]
fn event_reaches_listeners_and_triggers_once() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let script = Script::waiting();
    let mut definition = ability(&script);
    definition.activation_policy = ActivationPolicy::OnGameplayEvent;
    let trigger = EventTrigger {
        source: TriggerSource::GameplayEvent,
        query: any_of(tags.marked),
    };
    definition.triggers = vec![trigger.clone(), trigger];
    let handle = rig.give(definition)?;
    assert!(rig.world.send_event(rig.actor, EventData::new(tags.marked)));
    assert_eq!(rig.active(handle), 1);
    assert_eq!(script.told(Step::Activated), 1);
    assert_eq!(
        rig.heard
            .count(|notice| matches!(notice, Notice::GameplayEvent(_))),
        1
    );
    rig.world.end_ability(handle, true);
    script.ignores_events.set(true);
    assert!(rig.world.send_event(rig.actor, EventData::new(tags.marked)));
    assert_eq!(rig.active(handle), 0);
    Ok(())
}
