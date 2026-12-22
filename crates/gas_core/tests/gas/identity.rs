use crate::world::fixture::{Fail, Outcome, Rig, infinite, rig};
use gas_core::identity::{
    AbilityHandle, DefinitionId, EffectHandle, EntityId, EntitySlots, Sequence,
};
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, ActivationContext, Flow, GrantOptions, RemovalPolicy,
    World,
};
use std::rc::Rc;

#[test]
fn sequence_never_rebinds() {
    let mut sequence = Sequence::default();
    assert_eq!(sequence.next(), Some(1));
    assert_eq!(sequence.next(), Some(2));
    let Some(mut slots) = EntitySlots::with_capacity(1) else {
        panic!("an issuer was available");
    };
    let first = slots.allocate();
    assert_eq!(slots.allocate(), None, "the capacity is declared");
    assert!(first.is_some_and(|id| slots.release(id)));
    let second = slots.allocate();
    assert_ne!(first, second, "a freed slot is a different entity");
    assert!(first.is_some_and(|id| !slots.contains(id) && !slots.release(id)));
    assert!(second.is_some_and(|id| slots.contains(id)));
}

#[test]
fn definition_id_is_the_hash_of_its_path() {
    let id = DefinitionId::from_path("res://abilities/fireball.tres");
    assert_eq!(id.map(DefinitionId::value), Some(2_394_842_201));
    assert_eq!(DefinitionId::from_path(""), None);
    assert_eq!(DefinitionId::new(0), None);
}

struct Idle;

impl Ability for Idle {
    fn activate(&self, _: &mut AbilityCx<'_>) -> Flow {
        Flow::Returned
    }
}

/// One world with the same history as any other made here: an actor, one
/// grant and one effect that stays.
struct Played {
    world: World,
    actor: EntityId,
    ability: AbilityHandle,
    effect: EffectHandle,
}

fn played() -> Result<Played, Fail> {
    let Rig {
        mut world, actor, ..
    } = rig()?;
    let definition = Rc::new(AbilityDefinition::new(Rc::new(|| {
        Some(Box::new(Idle) as Box<dyn Ability>)
    })));
    let ability = world
        .grant(actor, &definition, GrantOptions::default())
        .map_err(|_| Fail::Missing)?;
    let effect = world
        .apply(actor, Some(actor), &Rc::new(infinite(Vec::new())), 1.0)
        .handle
        .ok_or(Fail::Missing)?;
    Ok(Played {
        world,
        actor,
        ability,
        effect,
    })
}

/// Query, activation and removal with the values of `stranger`, all refused,
/// leaving `own` as it was.
fn refuses(own: &mut Played, stranger: (EntityId, AbilityHandle, EffectHandle)) {
    let (actor, ability, effect) = stranger;
    assert!(!own.world.contains(actor));
    assert!(own.world.attributes(actor).is_none());
    assert!(own.world.ability(ability).is_none());
    assert!(own.world.effect(effect).is_none());
    assert!(own.world.abilities(actor).next().is_none());
    let context = ActivationContext::default();
    assert!(own.world.try_activate(ability, context).is_err());
    let removal = RemovalPolicy::CancelImmediately;
    assert!(own.world.remove_ability(ability, removal).is_err());
    assert!(own.world.remove_effect(effect, None).is_err());
}

fn untouched(own: &Played) {
    assert!(own.world.ability(own.ability).is_some());
    assert!(own.world.effect(own.effect).is_some());
    assert_eq!(own.world.abilities(own.actor).count(), 1);
    assert_eq!(own.world.effects(own.actor).len(), 1);
}

/// The values of one world do nothing to another with the same history, nor to
/// the one that takes its place, and a world keeps its own while it is lent.
#[test]
fn a_value_of_one_world_is_refused_by_another_with_the_same_history() -> Outcome {
    let (first, mut second) = (played()?, played()?);
    let kept = (first.actor, first.ability, first.effect);
    refuses(&mut second, kept);
    untouched(&second);

    drop(first);
    let mut again = played()?;
    refuses(&mut again, kept);
    untouched(&again);

    // A loan swaps the world with a stand-in and swaps it back.
    let mut stand_in = played()?;
    std::mem::swap(&mut again.world, &mut stand_in.world);
    assert!(!again.world.contains(again.actor));
    assert!(again.world.ability(again.ability).is_none());
    assert!(again.world.effect(again.effect).is_none());
    std::mem::swap(&mut again.world, &mut stand_in.world);
    untouched(&again);
    let context = ActivationContext::default();
    assert!(again.world.try_activate(again.ability, context).is_ok());
    Ok(())
}

/// Two sets of slots with the same history still make ids that are not equal.
#[test]
fn slots_of_two_worlds_do_not_share_identities() {
    let (Some(mut a), Some(mut b)) = (EntitySlots::with_capacity(1), EntitySlots::with_capacity(1))
    else {
        panic!("two issuers were available");
    };
    let (Some(from_a), Some(from_b)) = (a.allocate(), b.allocate()) else {
        panic!("one slot was declared");
    };
    assert_ne!(from_a, from_b);
    assert!(a.contains(from_a) && !a.contains(from_b));
    assert!(!b.contains(from_a) && !b.release(from_a));
    assert!(b.contains(from_b), "a refused release changed nothing");
}
