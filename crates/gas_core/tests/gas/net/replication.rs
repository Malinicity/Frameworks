//! Who may say what, the names both ends share, and the state of an entity.

use crate::abilities::{Script, ability, small};
use crate::attributes::fixture::{ATTACK, Bounded, HEALTH, MAX_HEALTH, driver_set};
use crate::world::fixture::{Fail, Outcome, Rig, infinite};
use gas_core::identity::EntityId;
use gas_core::net::{
    Catalog, CatalogError, Message, MessageKind, NetEntityId, NetState, Registry, ReplicationMode,
    Role, Start, accepts, delta_between,
};
use gas_core::net::{accepts_remote_end, accepts_remote_start, apply, honours_request, start_for};
use gas_core::tags::Match;
use gas_core::world::{
    ActivationContext, EntitySetup, NetExecutionPolicy, NetSecurityPolicy, World,
};
use std::rc::Rc;

#[test]
fn authority_decides_who_may_say_and_start_what() -> Outcome {
    use MessageKind as Kind;
    let id = NetEntityId::new(1).ok_or(Fail::Missing)?;
    let asked = [
        Kind::ActivationRequest,
        Kind::TargetData,
        Kind::GenericConfirm,
        Kind::InputPressed,
        Kind::StateAck,
    ];
    for kind in asked {
        let mut message = Message::new(kind, id);
        message.definition = gas_core::identity::DefinitionId::new(1);
        message.prediction = std::num::NonZeroI64::new(1)
            .map(|value| gas_core::net::PredictionKey { peer: 2, value });
        message.run = std::num::NonZeroI64::new(1);
        message.sequence = 1;
        message.body = gas_core::net::Body::Aim(Default::default());
        assert!(accepts(Role::Authority, &message), "{kind:?}");
        assert!(!accepts(Role::Client, &message), "{kind:?}");
    }
    let mut grant = Message::new(Kind::Grant, id);
    assert!(!accepts(Role::Client, &grant));
    grant.definition = gas_core::identity::DefinitionId::new(1);
    assert!(accepts(Role::Client, &grant));
    assert!(!accepts(Role::Authority, &grant));
    use NetExecutionPolicy as Policy;
    for (policy, client) in [
        (Policy::LocalOnly, Start::RunNow),
        (Policy::LocalPredicted, Start::PredictAndAsk),
        (Policy::ServerInitiated, Start::AskAndWait),
        (Policy::ServerOnly, Start::Refused),
    ] {
        assert_eq!(start_for(false, policy), client);
        assert_eq!(start_for(true, policy), Start::RunNow);
        assert_eq!(honours_request(true, policy), client != Start::Refused);
        assert!(!honours_request(false, policy));
    }
    use NetSecurityPolicy as Security;
    for (security, starts, ends) in [
        (Security::ClientOrServer, true, true),
        (Security::ServerOnlyExecution, false, true),
        (Security::ServerOnlyTermination, true, false),
        (Security::ServerOnly, false, false),
    ] {
        assert_eq!(accepts_remote_start(security), starts);
        assert_eq!(accepts_remote_end(security, true), ends);
        assert!(!accepts_remote_end(security, false));
    }
    Ok(())
}

#[test]
fn the_catalog_refuses_empty_repeated_and_colliding_names() -> Outcome {
    let mut catalog = Catalog::default();
    let first = catalog.register("Ab").map_err(|_| Fail::Missing)?;
    assert_eq!(catalog.register(""), Err(CatalogError::Empty));
    assert_eq!(catalog.register("Ab"), Err(CatalogError::Duplicate));
    // Both hash to the same number.
    assert_eq!(catalog.register("BA"), Err(CatalogError::Collision));
    assert!(catalog.knows(first));
    assert_eq!(catalog.attribute("Health", HEALTH), Ok(()));
    assert_eq!(
        catalog.attribute("Health", ATTACK),
        Err(CatalogError::Duplicate)
    );
    assert_eq!(
        catalog.attribute("Vigor", HEALTH),
        Err(CatalogError::Duplicate)
    );
    assert_eq!(catalog.attribute("", ATTACK), Err(CatalogError::Empty));
    Ok(())
}

#[test]
fn a_registration_binds_one_entity_to_one_number() -> Outcome {
    let mut rig = small()?;
    let other = crate::world::fixture::spawn(&mut rig.world)?;
    let one = NetEntityId::new(1).ok_or(Fail::Missing)?;
    let two = NetEntityId::new(2).ok_or(Fail::Missing)?;
    let mut registry = Registry::default();
    assert!(registry.register(one, rig.actor, Some(7), None));
    assert!(registry.register(one, rig.actor, Some(7), None));
    assert!(!registry.register(one, other, Some(7), None));
    assert!(!registry.register(one, rig.actor, Some(8), None));
    assert!(!registry.register(two, rig.actor, Some(7), None));
    assert!(registry.is_owned_by(one, 7));
    assert_eq!(registry.id_of(rig.actor), Some(one));
    assert_eq!(
        registry.mode_of(one, ReplicationMode::Mixed),
        ReplicationMode::Mixed
    );
    assert!(registry.set_mode(one, Some(ReplicationMode::Full)));
    assert_eq!(
        registry.mode_of(one, ReplicationMode::Mixed),
        ReplicationMode::Full
    );
    assert!(registry.set_owner(one, None));
    assert!(!registry.is_owned_by(one, 7));
    registry.forget(one);
    assert_eq!(registry.entity(one), None);
    assert!(registry.register(two, rig.actor, None, None));
    Ok(())
}

struct Scene {
    rig: Rig,
    catalog: Catalog,
    numbers: gas_core::net::EffectNumbers,
}

/// An actor with a running replicated ability, one effect and one tag.
fn scene() -> Result<Scene, Fail> {
    let mut rig = small()?;
    let mut catalog = Catalog::default();
    let named = |catalog: &mut Catalog, name| catalog.register(name).map_err(|_| Fail::Missing);
    catalog
        .attribute("Health", HEALTH)
        .and_then(|()| catalog.attribute("MaxHealth", MAX_HEALTH))
        .map_err(|_| Fail::Missing)?;
    let mut definition = ability(&Script::waiting());
    definition.id = Some(named(&mut catalog, "Ability.Dash")?);
    definition.replicated = true;
    let handle = rig.give(definition)?;
    rig.world
        .try_activate(handle, ActivationContext::default())
        .map_err(|_| Fail::Missing)?;
    let mut held = infinite(Vec::new());
    held.id = Some(named(&mut catalog, "Effect.Aura")?);
    rig.hold(held)?;
    rig.world.add_tag(rig.actor, rig.tags.marked);
    Ok(Scene {
        rig,
        catalog,
        numbers: Default::default(),
    })
}

impl Scene {
    fn read(&mut self, mode: ReplicationMode, owner: bool) -> NetState {
        let (world, actor) = (&self.rig.world, self.rig.actor);
        self.numbers
            .snapshot(world, &self.catalog, actor, mode, owner)
    }
}

fn health(state: &NetState) -> Option<f64> {
    state
        .attributes
        .iter()
        .find(|(name, _)| &**name == "Health")
        .map(|(_, value)| *value)
}

#[test]
fn a_snapshot_shows_each_peer_what_the_mode_allows() -> Outcome {
    let mut scene = scene()?;
    let owner = scene.read(ReplicationMode::Mixed, true);
    assert_eq!(owner.abilities.len(), 1);
    assert_eq!(owner.running_abilities, owner.abilities);
    assert_eq!(owner.effects.len(), 1);
    assert!(owner.tags.iter().any(|(tag, _)| &**tag == "State.Marked"));
    assert!(health(&owner).is_some());
    assert_eq!(owner.attributes.len(), 2);
    let watcher = scene.read(ReplicationMode::Mixed, false);
    assert!(watcher.running_abilities.is_empty() && watcher.effects.is_empty());
    assert_eq!(watcher.abilities, owner.abilities);
    assert!(
        scene
            .read(ReplicationMode::Minimal, true)
            .effects
            .is_empty()
    );
    assert_eq!(
        scene.read(ReplicationMode::Full, false).effects,
        owner.effects
    );
    Ok(())
}

#[test]
fn a_delta_carries_only_what_changed() -> Outcome {
    let mut scene = scene()?;
    let before = scene.read(ReplicationMode::Full, true);
    assert!(delta_between(&before, &before).is_empty());
    scene.rig.set_base(HEALTH, 12.0)?;
    scene
        .rig
        .world
        .remove_tag(scene.rig.actor, scene.rig.tags.marked);
    let held = before.effects.first().ok_or(Fail::Missing)?.id;
    let handle = scene
        .rig
        .world
        .effects(scene.rig.actor)
        .first()
        .and_then(|effect| effect.handle())
        .ok_or(Fail::Missing)?;
    scene
        .rig
        .world
        .remove_effect(handle, None)
        .map_err(|_| Fail::Missing)?;
    let after = scene.read(ReplicationMode::Full, true);
    let change = delta_between(&before, &after);
    assert!(change.delta);
    assert_eq!(health(&change), Some(12.0));
    assert_eq!(change.attributes.len(), 1);
    assert!(
        change
            .removed_tags
            .iter()
            .any(|tag| &**tag == "State.Marked")
    );
    assert_eq!(change.ended_effects, [held]);
    assert!(change.abilities.is_empty() && change.revoked_abilities.is_empty());
    assert_eq!(before.merged(&change).attributes, after.attributes);
    Ok(())
}

fn second(world: &mut World) -> Result<EntityId, Fail> {
    Ok(world.spawn(&EntitySetup {
        sets: vec![driver_set(Rc::new(Bounded(&[(HEALTH, MAX_HEALTH)]))).into()],
        ..EntitySetup::default()
    })?)
}

fn value(world: &World, entity: EntityId) -> Option<(f64, f64)> {
    let held = world.attributes(entity)?;
    Some((held.base(HEALTH)?, held.current(HEALTH)?))
}

fn holds(world: &World, entity: EntityId, rig_tag: gas_core::tags::TagId) -> bool {
    world
        .tags(entity)
        .is_some_and(|held| held.has(rig_tag, Match::Exact))
}

#[test]
fn a_state_is_taken_whole_or_not_at_all() -> Outcome {
    let mut scene = scene()?;
    let marked = scene.rig.tags.marked;
    let copy = second(&mut scene.rig.world)?;
    let mut state = NetState::snapshot();
    state.attributes.push(("Health".into(), 40.0));
    state.current_attributes.push(("Health".into(), 35.0));
    state.tags.push(("State.Marked".into(), 2));
    assert!(apply(&state, &mut scene.rig.world, &scene.catalog, copy));
    assert_eq!(value(&scene.rig.world, copy), Some((40.0, 35.0)));
    assert!(holds(&scene.rig.world, copy, marked));
    let mut unknown = NetState::delta();
    unknown.attributes.push(("Health".into(), 1.0));
    unknown.attributes.push(("Luck".into(), 1.0));
    unknown.removed_tags.push("State.Marked".into());
    let mut over = NetState::delta();
    over.current_attributes.push(("Health".into(), 1e6));
    over.removed_tags.push("State.Marked".into());
    let mut nameless = NetState::delta();
    nameless.current_attributes.push(("Health".into(), 2.0));
    nameless.tags.push(("State.Unheard".into(), 1));
    for refused in [unknown, over, nameless] {
        assert!(!apply(&refused, &mut scene.rig.world, &scene.catalog, copy));
        assert_eq!(value(&scene.rig.world, copy), Some((40.0, 35.0)));
        assert!(holds(&scene.rig.world, copy, marked));
    }
    // A snapshot also drops what it does not name.
    assert!(apply(
        &NetState::snapshot(),
        &mut scene.rig.world,
        &scene.catalog,
        copy
    ));
    assert!(!holds(&scene.rig.world, copy, marked));
    // What the authority said stands until something here writes over it.
    assert_eq!(value(&scene.rig.world, copy), Some((40.0, 35.0)));
    scene.rig.world.set_base(copy, HEALTH, 30.0)?;
    assert_eq!(value(&scene.rig.world, copy), Some((30.0, 30.0)));
    Ok(())
}
