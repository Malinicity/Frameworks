//! What a scope holds: counted tags and effects that only grant tags,
//! exchanged as one change and taken away only by whoever holds them.

use super::fixture::*;
use crate::attributes::fixture::ATTACK;
use gas_core::effects::{Component, DurationPolicy, EffectDefinition, EffectQuery};
use gas_core::identity::EntityId;
use gas_core::tags::{TagChange, TagId, TagNotice};
use gas_core::world::{Limits, Notice, ScopeHold, ScopeRefusal, ScopeSet, World};
use std::rc::Rc;

fn granting(tag: TagId) -> Rc<EffectDefinition> {
    let mut definition = EffectDefinition::new(DurationPolicy::Infinite);
    definition.components.push(Component::TargetTags(vec![tag]));
    Rc::new(definition)
}

fn scope(tags: &[TagId], effects: &[Rc<EffectDefinition>]) -> ScopeSet {
    ScopeSet {
        tags: tags.to_vec(),
        effects: effects.to_vec(),
    }
}

fn swap(
    world: &mut World,
    owner: EntityId,
    holds: &mut [ScopeHold],
    entering: &[Option<&ScopeSet>],
) -> Result<(), ScopeRefusal> {
    let change = world.stage_scope(owner, holds, entering)?;
    world.publish_scope(change);
    Ok(())
}

fn holds_of(world: &World, owner: EntityId, tag: TagId) -> u32 {
    world.tags(owner).map_or(0, |held| held.count_exact(tag))
}

fn gone(tag: TagId) -> impl Fn(&Notice) -> bool {
    move |notice| matches!(notice, Notice::Tag(TagNotice::Removed(gone)) if *gone == tag)
}

#[test]
fn a_scope_takes_and_gives_back_exactly_once() -> Outcome {
    let mut rig = rig()?;
    let (stunned, burning) = (rig.tags.stunned, rig.tags.burning);
    let set = scope(&[stunned], &[granting(burning)]);
    let mut holds = [ScopeHold::default()];
    swap(&mut rig.world, rig.actor, &mut holds, &[Some(&set)]).map_err(|_| Fail::Missing)?;
    assert!(rig.has_tag(stunned) && rig.has_tag(burning));
    assert_eq!(rig.count(), 1);
    for _ in 0..2 {
        swap(&mut rig.world, rig.actor, &mut holds, &[]).map_err(|_| Fail::Missing)?;
        assert!(!rig.has_tag(stunned) && !rig.has_tag(burning));
        assert_eq!(rig.count(), 0);
    }
    assert_eq!(rig.heard.count(gone(stunned)), 1);
    assert_eq!(rig.heard.count(gone(burning)), 1);
    Ok(())
}

#[test]
fn nobody_hears_of_a_change_before_it_is_published() -> Outcome {
    let mut rig = rig()?;
    let set = scope(&[rig.tags.stunned], &[granting(rig.tags.burning)]);
    let mut holds = [ScopeHold::default()];
    let change = rig
        .world
        .stage_scope(rig.actor, &mut holds, &[Some(&set)])
        .map_err(|_| Fail::Missing)?;
    assert_eq!(rig.heard.0.borrow().len(), 0);
    assert!(rig.has_tag(rig.tags.stunned));
    rig.world.publish_scope(change);
    let added = |notice: &Notice| matches!(notice, Notice::EffectAdded(_));
    assert_eq!(rig.heard.count(added), 1);
    Ok(())
}

#[test]
fn a_tag_that_changes_hands_never_leaves() -> Outcome {
    let mut rig = rig()?;
    let (stunned, burning, marked) = (rig.tags.stunned, rig.tags.burning, rig.tags.marked);
    let before = scope(&[stunned, burning], &[granting(marked)]);
    let after = scope(&[stunned], &[granting(marked)]);
    let mut holds = [ScopeHold::default()];
    swap(&mut rig.world, rig.actor, &mut holds, &[Some(&before)]).map_err(|_| Fail::Missing)?;
    rig.heard.0.borrow_mut().clear();
    swap(&mut rig.world, rig.actor, &mut holds, &[Some(&after)]).map_err(|_| Fail::Missing)?;
    assert_eq!(rig.heard.count(gone(stunned)), 0);
    assert_eq!(rig.heard.count(gone(marked)), 0);
    assert_eq!(rig.heard.count(gone(burning)), 1);
    assert_eq!(holds_of(&rig.world, rig.actor, stunned), 1);
    assert_eq!(holds_of(&rig.world, rig.actor, marked), 1);
    Ok(())
}

#[test]
fn two_owners_and_two_levels_hold_their_own() -> Outcome {
    let mut rig = rig()?;
    let other = spawn(&mut rig.world)?;
    let stunned = rig.tags.stunned;
    let set = scope(&[stunned], &[]);
    let mut mine = [ScopeHold::default(), ScopeHold::default()];
    let mut theirs = [ScopeHold::default()];
    let both = [Some(&set), Some(&set)];
    swap(&mut rig.world, rig.actor, &mut mine, &both).map_err(|_| Fail::Missing)?;
    swap(&mut rig.world, other, &mut theirs, &[Some(&set)]).map_err(|_| Fail::Missing)?;
    assert_eq!(holds_of(&rig.world, rig.actor, stunned), 2);
    // The deeper level leaves and the one above keeps what it holds.
    swap(&mut rig.world, rig.actor, &mut mine[1..], &[]).map_err(|_| Fail::Missing)?;
    assert_eq!(holds_of(&rig.world, rig.actor, stunned), 1);
    assert_eq!(holds_of(&rig.world, other, stunned), 1);
    Ok(())
}

#[test]
fn a_full_entity_exchanges_scopes_of_the_same_size() -> Outcome {
    let mut rig = rig_with(Limits {
        tags: 2,
        effects: 1,
        ..Limits::default()
    })?;
    let (stunned, burning, marked) = (rig.tags.stunned, rig.tags.burning, rig.tags.marked);
    let first = scope(&[stunned], &[granting(burning)]);
    let second = scope(&[marked], &[granting(burning)]);
    let mut holds = [ScopeHold::default()];
    swap(&mut rig.world, rig.actor, &mut holds, &[Some(&first)]).map_err(|_| Fail::Missing)?;
    swap(&mut rig.world, rig.actor, &mut holds, &[Some(&second)]).map_err(|_| Fail::Missing)?;
    assert!(rig.has_tag(marked) && rig.has_tag(burning) && !rig.has_tag(stunned));
    assert_eq!(rig.count(), 1);
    Ok(())
}

#[test]
fn a_refused_change_leaves_everything_and_tells_nobody() -> Outcome {
    let mut rig = rig_with(Limits {
        tags: 2,
        effects: 1,
        ..Limits::default()
    })?;
    let (stunned, burning, marked) = (rig.tags.stunned, rig.tags.burning, rig.tags.marked);
    let held = scope(&[stunned], &[granting(burning)]);
    let mut holds = [ScopeHold::default(), ScopeHold::default()];
    swap(&mut rig.world, rig.actor, &mut holds, &[Some(&held)]).map_err(|_| Fail::Missing)?;
    rig.heard.0.borrow_mut().clear();

    let too_many_effects = scope(&[], &[granting(burning), granting(marked)]);
    let too_many_tags = scope(&[stunned, marked], &[granting(burning)]);
    let mut modifying = EffectDefinition::new(DurationPolicy::Infinite);
    modifying.modifiers.push(add(ATTACK, 1.0));
    let unsupported = scope(&[marked], &[Rc::new(modifying)]);
    let refusals = [
        (too_many_effects, ScopeRefusal::Full),
        (too_many_tags, ScopeRefusal::Full),
        (unsupported, ScopeRefusal::Unsupported),
    ];
    for (set, refusal) in refusals {
        let result = swap(&mut rig.world, rig.actor, &mut holds, &[Some(&set)]);
        assert_eq!(result, Err(refusal));
    }
    assert_eq!(rig.heard.0.borrow().len(), 0);
    assert!(rig.has_tag(stunned) && rig.has_tag(burning) && !rig.has_tag(marked));
    swap(&mut rig.world, rig.actor, &mut holds, &[]).map_err(|_| Fail::Missing)?;
    assert_eq!(rig.count(), 0);
    assert!(!rig.has_tag(stunned));
    Ok(())
}

#[test]
fn an_immune_entity_refuses_the_whole_scope() -> Outcome {
    let mut rig = rig()?;
    let (stunned, burning) = (rig.tags.stunned, rig.tags.burning);
    let mut ward = infinite(Vec::new());
    ward.components.push(Component::Immunity(EffectQuery {
        granted_tags: any_of(burning),
        ..EffectQuery::default()
    }));
    rig.hold(ward)?;
    let set = scope(&[stunned], &[granting(burning)]);
    let mut holds = [ScopeHold::default()];
    let result = swap(&mut rig.world, rig.actor, &mut holds, &[Some(&set)]);
    assert_eq!(result, Err(ScopeRefusal::Immune));
    assert!(!rig.has_tag(stunned));
    Ok(())
}

#[test]
fn only_its_holder_takes_a_scoped_contribution_away() -> Outcome {
    let mut rig = rig()?;
    let (stunned, burning) = (rig.tags.stunned, rig.tags.burning);
    let set = scope(&[stunned], &[granting(burning)]);
    let mut holds = [ScopeHold::default()];
    swap(&mut rig.world, rig.actor, &mut holds, &[Some(&set)]).map_err(|_| Fail::Missing)?;
    let handle = rig
        .world
        .effects(rig.actor)
        .first()
        .and_then(|held| held.handle());
    let handle = handle.ok_or(Fail::Missing)?;

    assert_eq!(rig.world.remove_tag(rig.actor, stunned), TagChange::None);
    assert_eq!(rig.world.clear_tag(rig.actor, burning), TagChange::None);
    assert!(!rig.world.set_tag_count(rig.actor, stunned, 0));
    assert!(rig.world.remove_effect(handle, None).is_err());
    assert!(rig.world.set_stack_count(handle, 2).is_err());
    assert_eq!(rig.world.remove_effects_with_tag(rig.actor, burning), 0);
    let mut cleanse = instant(Vec::new());
    cleanse.components.push(Component::RemoveOther(EffectQuery {
        granted_tags: any_of(burning),
        ..EffectQuery::default()
    }));
    assert!(rig.apply(cleanse).is_ok());
    assert!(rig.has_tag(stunned) && rig.has_tag(burning));

    // A loose hold of the same tag is still anybody's.
    rig.world.add_tag(rig.actor, stunned);
    assert_eq!(
        rig.world.clear_tag(rig.actor, stunned),
        TagChange::Decremented
    );
    assert_eq!(holds_of(&rig.world, rig.actor, stunned), 1);
    rig.world.add_tag(rig.actor, stunned);
    swap(&mut rig.world, rig.actor, &mut holds, &[]).map_err(|_| Fail::Missing)?;
    assert_eq!(holds_of(&rig.world, rig.actor, stunned), 1);
    Ok(())
}

#[test]
fn a_hold_of_an_entity_that_was_reset_touches_nothing() -> Outcome {
    let mut rig = rig()?;
    let stunned = rig.tags.stunned;
    let set = scope(&[stunned], &[granting(rig.tags.burning)]);
    let mut holds = [ScopeHold::default()];
    swap(&mut rig.world, rig.actor, &mut holds, &[Some(&set)]).map_err(|_| Fail::Missing)?;
    rig.world.reset(rig.actor).map_err(|_| Fail::Missing)?;
    assert!(!rig.has_tag(stunned) && rig.count() == 0);
    rig.world.add_tag(rig.actor, stunned);
    swap(&mut rig.world, rig.actor, &mut holds, &[]).map_err(|_| Fail::Missing)?;
    assert_eq!(holds_of(&rig.world, rig.actor, stunned), 1);
    Ok(())
}

#[test]
fn a_hold_is_refused_for_an_entity_that_is_not_its_own() -> Outcome {
    let mut rig = rig()?;
    let other = spawn(&mut rig.world)?;
    let set = scope(&[rig.tags.stunned], &[]);
    let mut holds = [ScopeHold::default()];
    swap(&mut rig.world, rig.actor, &mut holds, &[Some(&set)]).map_err(|_| Fail::Missing)?;
    let result = swap(&mut rig.world, other, &mut holds, &[]);
    assert_eq!(result, Err(ScopeRefusal::Foreign));
    assert!(rig.has_tag(rig.tags.stunned));
    rig.world.dispose(other).map_err(|_| Fail::Missing)?;
    let mut fresh = [ScopeHold::default()];
    let result = swap(&mut rig.world, other, &mut fresh, &[Some(&set)]);
    assert_eq!(result, Err(ScopeRefusal::Gone));
    Ok(())
}

/// Resets its entity when the first tag of the change is told.
struct Undoer(TagId);

impl gas_core::world::Listener for Undoer {
    fn notify(&self, world: &mut World, entity: EntityId, notice: &Notice) {
        if matches!(notice, Notice::Tag(TagNotice::Added(tag)) if *tag == self.0) {
            let _already_gone = world.reset(entity);
        }
    }
}

#[test]
fn a_listener_may_reset_the_entity_while_a_change_is_told() -> Outcome {
    let mut rig = rig()?;
    let stunned = rig.tags.stunned;
    let listener = Rc::new(Undoer(stunned));
    rig.world.listen(rig.actor, listener).ok_or(Fail::Missing)?;
    let set = scope(&[stunned], &[granting(rig.tags.burning)]);
    let mut holds = [ScopeHold::default()];
    swap(&mut rig.world, rig.actor, &mut holds, &[Some(&set)]).map_err(|_| Fail::Missing)?;
    assert!(!rig.has_tag(stunned) && rig.count() == 0);
    swap(&mut rig.world, rig.actor, &mut holds, &[]).map_err(|_| Fail::Missing)?;
    assert!(holds[0].is_empty());
    Ok(())
}
