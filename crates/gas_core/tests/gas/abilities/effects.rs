//! Effects that grant, block and cancel abilities.

use super::fixture::{Script, Step, ability, small};
use crate::world::fixture::{Fail, Outcome, any_of, infinite};
use gas_core::effects::{AbilityGrant, ApplicationStatus, Component, GrantRemoval};
use gas_core::identity::DefinitionId;
use gas_core::world::{ActivationContext, ActivationError, ActivationPolicy};
use std::rc::Rc;

fn granting(ability: DefinitionId, removal: GrantRemoval) -> AbilityGrant {
    AbilityGrant {
        ability,
        level: None,
        input: None,
        removal,
    }
}

fn id(value: u32) -> Result<DefinitionId, Fail> {
    DefinitionId::new(value).ok_or(Fail::Missing)
}

#[test]
fn granted_abilities_follow_effect_lifetime() -> Outcome {
    for (removal, stays, running) in [
        (GrantRemoval::CancelAndRemove, false, 0),
        (GrantRemoval::RemoveOnActiveEnd, true, 1),
        (GrantRemoval::Keep, true, 1),
    ] {
        let mut rig = small()?;
        let script = Script::waiting();
        let mut definition = ability(&script);
        definition.id = Some(id(7)?);
        definition.activation_policy = ActivationPolicy::OnGranted;
        rig.world.define_ability(Rc::new(definition));
        let mut effect = infinite(Vec::new());
        effect.components = vec![Component::GrantAbilities(vec![granting(id(7)?, removal)])];
        let held = rig.hold(effect)?;
        let handle = rig.world.abilities(rig.actor).next().ok_or(Fail::Missing)?;
        assert_eq!(rig.world.effect_that_granted(handle), Some(held));
        assert_eq!(rig.active(handle), 1);

        assert!(rig.world.remove_effect(held, None).is_ok());
        assert_eq!(rig.granted(handle), stays);
        assert_eq!(rig.active(handle), running);
        rig.world.end_ability(handle, true);
        assert_eq!(rig.granted(handle), removal == GrantRemoval::Keep);
    }
    Ok(())
}

#[test]
fn an_ability_no_one_declared_refuses_the_whole_effect() -> Outcome {
    let mut rig = small()?;
    let script = Script::waiting();
    let mut definition = ability(&script);
    definition.id = Some(id(7)?);
    rig.world.define_ability(Rc::new(definition));
    let mut effect = infinite(Vec::new());
    effect.components = vec![Component::GrantAbilities(vec![
        granting(id(7)?, GrantRemoval::CancelAndRemove),
        granting(id(8)?, GrantRemoval::CancelAndRemove),
    ])];
    let result = rig.apply(effect);
    assert_eq!(result.status, ApplicationStatus::ComponentRejected);
    assert_eq!(rig.count(), 0);
    assert_eq!(rig.world.abilities(rig.actor).count(), 0);
    assert_eq!(script.told(Step::Granted), 0);
    Ok(())
}

#[test]
fn an_effect_blocks_and_cancels_abilities_by_tag() -> Outcome {
    let mut rig = small()?;
    let tags = rig.tags;
    let script = Script::waiting();
    let mut definition = ability(&script);
    definition.ability_tags = vec![tags.burning];
    let handle = rig.give(definition)?;
    rig.start(handle)?;

    let mut silence = infinite(Vec::new());
    silence.components = vec![
        Component::CancelAbilities(any_of(tags.burning)),
        Component::BlockAbilities(any_of(tags.burning)),
    ];
    let held = rig.hold(silence)?;
    assert_eq!(rig.active(handle), 0);
    let refused = rig.world.try_activate(handle, ActivationContext::default());
    assert_eq!(refused.err(), Some(ActivationError::BlockedByActiveAbility));
    assert!(rig.world.remove_effect(held, None).is_ok());
    rig.start(handle)?;
    Ok(())
}
