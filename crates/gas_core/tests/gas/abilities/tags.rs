//! Abilities that block and cancel one another by tag.

use super::fixture::{Script, Step, ability, small};
use crate::world::fixture::{Outcome, any_of};
use gas_core::world::{ActivationContext, ActivationError, InstancingPolicy, TagRelationship};
use std::rc::Rc;

#[test]
fn an_active_ability_blocks_and_cancels_others_by_query() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let victim_script = Script::waiting();
    let mut victim = ability(&victim_script);
    victim.ability_tags = vec![tags.burning];
    let victim = rig.give(victim)?;
    let script = Script::waiting();
    let mut heavy = ability(&script);
    heavy.ability_tags = vec![tags.burning];
    heavy.cancel_abilities = any_of(tags.burning);
    heavy.block_abilities = any_of(tags.burning);
    let heavy = rig.give(heavy)?;

    rig.start(victim)?;
    rig.start(heavy)?;
    assert_eq!(rig.active(victim), 0);
    assert_eq!(rig.active(heavy), 1, "an ability spares itself by default");
    let refused = rig.world.try_activate(victim, ActivationContext::default());
    assert_eq!(refused.err(), Some(ActivationError::BlockedByActiveAbility));
    assert_eq!(victim_script.told(Step::Ended(true)), 1);
    Ok(())
}

#[test]
fn an_ability_that_refuses_cancellation_survives_another() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let stubborn_script = Script::waiting();
    stubborn_script.refuses_cancel.set(true);
    let mut stubborn = ability(&stubborn_script);
    stubborn.ability_tags = vec![tags.burning];
    let stubborn = rig.give(stubborn)?;
    rig.start(stubborn)?;
    rig.world
        .cancel_abilities_with_tags(rig.actor, &[tags.burning]);
    assert_eq!(rig.active(stubborn), 1);
    rig.world.cancel_all_abilities(rig.actor);
    assert_eq!(rig.active(stubborn), 0);
    Ok(())
}

#[test]
fn activation_owned_tags_are_held_once_across_executions() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let script = Script::waiting();
    let mut definition = ability(&script);
    definition.instancing_policy = InstancingPolicy::PerExecution;
    definition.activation_owned_tags = vec![tags.marked];
    let handle = rig.give(definition)?;
    rig.start(handle)?;
    rig.start(handle)?;
    let count = rig
        .world
        .tags(rig.actor)
        .map(|held| held.count_exact(tags.marked));
    assert_eq!(count, Some(1));
    rig.world.end_ability(handle, true);
    assert!(!rig.has_tag(tags.marked));
    Ok(())
}

#[test]
fn tag_relationships_block_and_cancel() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let table: Rc<[TagRelationship]> = Rc::from(vec![
        TagRelationship {
            ability: any_of(tags.burning),
            blocks: any_of(tags.marked),
            ..TagRelationship::default()
        },
        TagRelationship {
            ability: any_of(tags.marked),
            blocked_by: any_of(tags.stunned),
            cancels: any_of(tags.burning),
            ..TagRelationship::default()
        },
    ]);
    assert_eq!(rig.world.set_tag_relationships(rig.actor, table), Ok(()));
    let script = Script::waiting();
    let mut burning = ability(&script);
    burning.ability_tags = vec![tags.burning];
    let burning = rig.give(burning)?;
    let mut marked = ability(&script);
    marked.ability_tags = vec![tags.marked];
    let marked = rig.give(marked)?;

    rig.start(burning)?;
    let refused = rig.world.try_activate(marked, ActivationContext::default());
    assert_eq!(refused.err(), Some(ActivationError::BlockedByActiveAbility));
    rig.world.end_ability(burning, true);
    rig.start(marked)?;
    assert_eq!(rig.active(burning), 0);
    rig.world.end_ability(marked, true);
    rig.world.add_tag(rig.actor, tags.stunned);
    let refused = rig.world.try_activate(marked, ActivationContext::default());
    assert_eq!(refused.err(), Some(ActivationError::BlockedTag));
    Ok(())
}
