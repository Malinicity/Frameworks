//! An entity written to a record and put on another one.

use crate::abilities::{Script, ability};
use crate::attributes::fixture::{ATTACK, DEFENSE, HEALTH, MANA, MAX_HEALTH, MAX_MANA};
use crate::world::fixture::{
    Fail, Heard, Outcome, Rig, add, close, infinite, lasting, periodic, rig, spawn, stacked,
};
use gas_core::effects::{
    AbilityGrant, Component, CueBinding, CueKind, EffectDefinition, GrantRemoval,
};
use gas_core::identity::{
    AbilityHandle, ActivationId, AttributeId, CueHandle, DefinitionId, EntityId,
};
use gas_core::library::Library;
use gas_core::net::Catalog;
use gas_core::signals::{
    Actor, CueParams, EffectContext, EventData, Origin, Place, TargetData, TargetHit,
};
use gas_core::tags::TagId;
use gas_core::world::{
    AbilityDefinition, ActivationContext, ActorInfo, Command, CommandKind, CommandStatus, CuePhase,
    DeliveryOrder, Derived, GrantOptions, GrantSource, Listener, Notice, RemovalPolicy,
    RestoreError, SaveError, World,
};
use snapshot::{SnapshotError, Writer};
use std::cell::Cell;
use std::rc::Rc;

fn named<T, E>(made: Result<T, E>) -> Result<T, Fail> {
    made.map_err(|_| Fail::Missing)
}

fn tagged(mut made: EffectDefinition, tag: TagId) -> EffectDefinition {
    made.components = vec![Component::TargetTags(vec![tag])];
    made
}

/// The attributes of the fixture under their names, and a few effects and abilities.
fn library(rig: &mut Rig) -> Result<Library, Fail> {
    let mut library = Library::default();
    let attributes = [
        ("Health", HEALTH),
        ("MaxHealth", MAX_HEALTH),
        ("Attack", ATTACK),
        ("Defense", DEFENSE),
        ("Mana", MANA),
        ("MaxMana", MAX_MANA),
    ];
    for (name, id) in attributes {
        named(library.attribute(name, id))?;
    }
    let buff = tagged(lasting(vec![add(MAX_HEALTH, 50.0)], 10.0), rig.tags.burning);
    named(library.effect("Buff", buff))?;
    let mut poison = periodic(vec![add(HEALTH, -5.0)], 1.0);
    poison.execute_on_application = true;
    for kind in [CueKind::OnApplication, CueKind::Persistent] {
        poison.cues.push(CueBinding {
            tag: rig.tags.burning,
            kind,
            magnitude_attribute: None,
            min_level: 0.0,
            max_level: 1.0,
            local_only: false,
        });
    }
    named(library.effect("Poison", poison))?;
    named(library.effect("Rage", stacked(infinite(vec![add(ATTACK, 2.0)]), 5)))?;
    let script = Script::waiting();
    let mut dash = ability(&script);
    let cooldown = tagged(lasting(Vec::new(), 8.0), rig.tags.marked);
    dash.cooldown_effect = Some(Rc::new(cooldown));
    named(library.ability("Dash", dash))?;
    let shout = named(library.ability("Shout", ability(&script)))?;
    let mut aura = infinite(Vec::new());
    aura.components = vec![Component::GrantAbilities(vec![AbilityGrant {
        ability: shout,
        level: None,
        input: None,
        removal: GrantRemoval::CancelAndRemove,
    }])];
    named(library.effect("Aura", aura))?;
    library.publish(&mut rig.world);
    Ok(library)
}

fn apply(rig: &mut Rig, library: &Library, name: &str) -> Result<(), Fail> {
    let definition = Rc::clone(library.find_effect(name).ok_or(Fail::Missing)?);
    let applied = rig.world.apply(rig.actor, None, &definition, 1.0);
    applied.handle.map(|_| ()).ok_or(Fail::Missing)
}

/// Everything a game can read of an entity.
#[derive(Debug, PartialEq)]
struct Reading {
    attributes: Vec<(AttributeId, f64, f64)>,
    tags: Vec<(TagId, u32)>,
    /// Definition, stacks, time left, time run and whether it is held back.
    effects: Vec<(Option<DefinitionId>, u32, f64, f64, bool)>,
    /// Name, level, input and where it came from.
    abilities: Vec<(String, f64, Option<u32>, String)>,
}

fn reading(world: &World, entity: EntityId) -> Result<Reading, Fail> {
    let attributes = world.attributes(entity).ok_or(Fail::Missing)?;
    let attributes = attributes
        .readings()
        .map(|(id, held)| (id, held.base, held.current))
        .collect();
    let tags = world.tags(entity).ok_or(Fail::Missing)?;
    let mut tags: Vec<_> = tags.tags().collect();
    tags.sort();
    let effects = world
        .effects(entity)
        .iter()
        .map(|active| {
            (
                active.spec().definition.id,
                active.stack_count(),
                active.time_remaining(),
                active.elapsed(),
                active.inhibited(),
            )
        })
        .collect();
    // What an effect grants comes back with its effect, so the list may be in another order.
    let mut abilities = Vec::new();
    for handle in world.abilities(entity) {
        let held = world.ability(handle).ok_or(Fail::Missing)?;
        let source = match held.source {
            Some(GrantSource::Named(name)) => name.to_string(),
            Some(GrantSource::Effect(_)) => "an effect".into(),
            _ => "nothing".into(),
        };
        let name = held.definition.name.to_string();
        abilities.push((name, held.level, held.input_id, source));
    }
    abilities.sort_by(|one, other| one.0.cmp(&other.0));
    Ok(Reading {
        attributes,
        tags,
        effects,
        abilities,
    })
}

/// The actor with a bit of everything on it.
fn busy() -> Result<(Rig, Library), Fail> {
    let mut rig = rig()?;
    let library = library(&mut rig)?;
    rig.world.add_tag(rig.actor, rig.tags.stunned);
    rig.world.add_tag(rig.actor, rig.tags.stunned);
    apply(&mut rig, &library, "Buff")?;
    rig.world.set_base(rig.actor, HEALTH, 130.0)?;
    apply(&mut rig, &library, "Poison")?;
    rig.world.advance(rig.actor, 1.5, None);
    apply(&mut rig, &library, "Rage")?;
    apply(&mut rig, &library, "Rage")?;
    let dash = Rc::clone(library.find_ability("Dash").ok_or(Fail::Missing)?);
    let options = GrantOptions {
        level: 3.0,
        input_id: Some(1),
        source: Some(GrantSource::Named(Rc::from("kit"))),
        ..GrantOptions::default()
    };
    let dashing = named(rig.world.grant(rig.actor, &dash, options))?;
    rig.world.commit_ability(dashing);
    apply(&mut rig, &library, "Aura")?;
    Ok((rig, library))
}

#[test]
fn a_saved_entity_comes_back_and_goes_on_as_it_was() -> Outcome {
    let (mut rig, library) = busy()?;
    let saved = named(
        rig.world
            .save(rig.actor, library.catalog(), &Derived::default()),
    )?;
    let before = reading(&rig.world, rig.actor)?;
    let other = spawn(&mut rig.world)?;
    assert_eq!(
        rig.world.restore(other, library.catalog(), &saved),
        Ok(Vec::new())
    );
    let after = reading(&rig.world, other)?;
    assert_eq!(after, before);
    // Written again it is the same record.
    let again = named(
        rig.world
            .save(other, library.catalog(), &Derived::default()),
    )?;
    assert_eq!(again, saved);
    // The clocks go on from where they were: the same ticks fall and the same effects end.
    for step in [0.4, 0.2, 3.0, 20.0] {
        rig.world.advance(rig.actor, step, None);
        rig.world.advance(other, step, None);
        assert_eq!(reading(&rig.world, other)?, reading(&rig.world, rig.actor)?);
    }
    Ok(())
}

#[test]
fn a_restored_ability_starts_with_no_activation_answer() -> Outcome {
    let (mut rig, library) = busy()?;
    let held: Vec<AbilityHandle> = rig.world.abilities(rig.actor).collect();
    for handle in held {
        // Answered one way or the other; either is kept on the grant.
        let answer = rig.world.try_activate(handle, ActivationContext::default());
        assert_eq!(rig.world.last_activation(handle), Some(answer));
        // These runs cannot be saved: only the answer stays behind.
        rig.world.end_ability(handle, true);
    }
    let saved = named(
        rig.world
            .save(rig.actor, library.catalog(), &Derived::default()),
    )?;
    let other = spawn(&mut rig.world)?;
    assert_eq!(
        rig.world.restore(other, library.catalog(), &saved),
        Ok(Vec::new())
    );
    let restored: Vec<AbilityHandle> = rig.world.abilities(other).collect();
    assert!(!restored.is_empty());
    for handle in restored {
        assert_eq!(rig.world.last_activation(handle), None);
    }
    Ok(())
}

#[test]
fn restoring_applies_nothing_again() -> Outcome {
    let (mut rig, library) = busy()?;
    let saved = named(
        rig.world
            .save(rig.actor, library.catalog(), &Derived::default()),
    )?;
    let health = rig
        .world
        .attributes(rig.actor)
        .and_then(|held| held.current(HEALTH));
    let other = spawn(&mut rig.world)?;
    let heard = Rc::new(Heard::default());
    rig.world
        .listen(other, heard.clone())
        .ok_or(Fail::Missing)?;
    assert_eq!(
        rig.world.restore(other, library.catalog(), &saved),
        Ok(Vec::new())
    );
    let restored = rig
        .world
        .attributes(other)
        .and_then(|held| held.current(HEALTH));
    assert!(close(
        restored.ok_or(Fail::Missing)?,
        health.ok_or(Fail::Missing)?
    ));
    let cue = |wanted: CueKind| {
        heard.count(|notice| matches!(notice, Notice::Cue { kind, .. } if *kind == wanted))
    };
    assert_eq!(cue(CueKind::OnApplication), 0);
    assert_eq!(cue(CueKind::Persistent), 1);
    let ran = heard.count(|notice| matches!(notice, Notice::EffectExecuted { .. }));
    assert_eq!(ran, 0);
    Ok(())
}

#[test]
fn what_someone_else_brings_is_left_out() -> Outcome {
    let (mut rig, library) = busy()?;
    let mut derived = Derived::default();
    let shout = Rc::clone(library.find_ability("Shout").ok_or(Fail::Missing)?);
    let worn = named(rig.world.grant(rig.actor, &shout, GrantOptions::default()))?;
    derived.ability(worn);
    let buff = rig.world.effects(rig.actor).iter().find_map(|active| {
        (active.spec().definition.id == DefinitionId::from_path("Buff"))
            .then(|| active.handle())
            .flatten()
    });
    derived.effect(buff.ok_or(Fail::Missing)?);
    rig.world.add_tag(rig.actor, rig.tags.stunned);
    derived.tag(rig.tags.stunned);
    let saved = named(rig.world.save(rig.actor, library.catalog(), &derived))?;
    let other = spawn(&mut rig.world)?;
    assert_eq!(
        rig.world.restore(other, library.catalog(), &saved),
        Ok(Vec::new())
    );
    let tags = rig.world.tags(other).ok_or(Fail::Missing)?;
    assert_eq!(tags.count_exact(rig.tags.stunned), 2);
    assert_eq!(tags.count_exact(rig.tags.burning), 0);
    let effects = rig.world.effects(other);
    assert!(
        effects
            .iter()
            .all(|active| active.spec().definition.id != DefinitionId::from_path("Buff"))
    );
    // Dash, which was granted, and Shout, which the aura grants: each once.
    let mut names: Vec<_> = rig
        .world
        .abilities(other)
        .filter_map(|handle| rig.world.ability(handle))
        .map(|held| held.definition.name.clone())
        .collect();
    names.sort();
    assert_eq!(names, ["Dash", "Shout"]);
    Ok(())
}

/// Fills every place for abilities the first time it hears of an effect.
struct Greedy {
    ability: Rc<AbilityDefinition>,
    done: Cell<bool>,
}

impl Listener for Greedy {
    fn notify(&self, world: &mut World, entity: EntityId, notice: &Notice) {
        if matches!(notice, Notice::EffectAdded(_)) && !self.done.replace(true) {
            while world
                .grant(entity, &self.ability, GrantOptions::default())
                .is_ok()
            {}
        }
    }
}

/// Resets the entity the first time it hears of an effect.
struct Restarts(Cell<bool>);

impl Listener for Restarts {
    fn notify(&self, world: &mut World, entity: EntityId, notice: &Notice) {
        if matches!(notice, Notice::EffectAdded(_)) && !self.0.replace(true) {
            assert!(world.reset(entity).is_ok());
        }
    }
}

#[test]
fn a_listener_cannot_take_the_place_of_a_saved_ability() -> Outcome {
    let (mut rig, library) = busy()?;
    let saved = named(
        rig.world
            .save(rig.actor, library.catalog(), &Derived::default()),
    )?;
    let other = spawn(&mut rig.world)?;
    let greedy = Greedy {
        ability: Rc::clone(library.find_ability("Shout").ok_or(Fail::Missing)?),
        done: Cell::new(false),
    };
    rig.world
        .listen(other, Rc::new(greedy))
        .ok_or(Fail::Missing)?;
    assert_eq!(
        rig.world.restore(other, library.catalog(), &saved),
        Ok(Vec::new())
    );
    let dash = rig
        .world
        .abilities(other)
        .filter_map(|handle| rig.world.ability(handle))
        .filter(|held| &*held.definition.name == "Dash")
        .count();
    assert_eq!(dash, 1);
    Ok(())
}

#[test]
fn an_entity_reset_while_it_is_restored_stays_empty() -> Outcome {
    let (mut rig, library) = busy()?;
    let saved = named(
        rig.world
            .save(rig.actor, library.catalog(), &Derived::default()),
    )?;
    let other = spawn(&mut rig.world)?;
    rig.world
        .listen(other, Rc::new(Restarts(Cell::new(false))))
        .ok_or(Fail::Missing)?;
    assert_eq!(
        rig.world.restore(other, library.catalog(), &saved),
        Ok(Vec::new())
    );
    assert!(rig.world.effects(other).is_empty());
    assert_eq!(rig.world.abilities(other).count(), 0);
    let tags = rig.world.tags(other).ok_or(Fail::Missing)?;
    assert_eq!(tags.tags().count(), 0);
    Ok(())
}

/// The handle of the ability of `entity` named `name`.
fn granted(world: &World, entity: EntityId, name: &str) -> Result<AbilityHandle, Fail> {
    world
        .abilities(entity)
        .find(|&handle| {
            world
                .ability(handle)
                .is_some_and(|held| &*held.definition.name == name)
        })
        .ok_or(Fail::Missing)
}

fn activation(handle: AbilityHandle) -> Command {
    Command::Activate {
        handle,
        context: ActivationContext::default(),
    }
}

fn settled(heard: &Heard) -> Vec<(CommandKind, CommandStatus)> {
    heard
        .0
        .borrow()
        .iter()
        .filter_map(|notice| match notice {
            Notice::CommandSettled(record) => Some((record.kind, record.status)),
            _ => None,
        })
        .collect()
}

#[test]
fn queued_commands_come_back_in_order_with_their_delay_and_run_once() -> Outcome {
    use CommandKind::{Activate, Event, SelfEvent};
    use CommandStatus::{Refused, Succeeded};
    // Dash is cooling down and the gone ability is nobody's. Shout is what the aura grants.
    let ready = [
        (Activate, Refused),
        (Activate, Succeeded),
        (Activate, Refused),
        (CommandKind::Remove, Succeeded),
    ];
    let delayed = [(SelfEvent, Succeeded), (Event, Succeeded)];
    for order in [DeliveryOrder::StrictFifo, DeliveryOrder::ReadyFirst] {
        let (mut rig, library) = busy()?;
        let actor = rig.actor;
        assert!(rig.world.set_delivery_order(actor, order));
        let shout = Rc::clone(library.find_ability("Shout").ok_or(Fail::Missing)?);
        let gone = named(rig.world.grant(actor, &shout, GrantOptions::default()))?;
        let dash = granted(&rig.world, actor, "Dash")?;
        let aura = granted(&rig.world, actor, "Shout")?;
        named(
            rig.world
                .remove_ability(gone, RemovalPolicy::CancelImmediately),
        )?;
        let said = Command::SelfEvent {
            tag: rig.tags.marked,
            magnitude: 4.0,
        };
        named(rig.world.enqueue_after(actor, 2.5, said))?;
        let mut hits = TargetData::new();
        hits.push(TargetHit::on(actor).at(Place::Space {
            position: [1.0, 2.0, 3.0],
            normal: [0.0, 1.0, 0.0],
        }));
        let mut event = EventData::new(rig.tags.marked);
        event.instigator = Some(actor);
        event.context = Some(EffectContext {
            ability: Some(dash),
            ..EffectContext::from(Actor::Entity(actor))
        });
        event.instigator_tags = Some(vec![rig.tags.stunned]);
        event.target_data = Some(Rc::new(hits));
        event.origin = Some(Origin(7));
        named(rig.world.enqueue_after(actor, 2.5, Command::Event(event)))?;
        // Half a second of the delay is served before the save.
        rig.world.advance(actor, 0.5, None);
        for handle in [dash, aura, gone] {
            named(rig.world.enqueue(actor, activation(handle)))?;
        }
        let remove = Command::Remove {
            handle: dash,
            policy: RemovalPolicy::CancelImmediately,
        };
        named(rig.world.enqueue(actor, remove))?;
        let saved = named(
            rig.world
                .save(actor, library.catalog(), &Derived::default()),
        )?;
        let other = spawn(&mut rig.world)?;
        let heard = Rc::new(Heard::default());
        rig.world
            .listen(other, heard.clone())
            .ok_or(Fail::Missing)?;
        assert_eq!(
            rig.world.restore(other, library.catalog(), &saved),
            Ok(Vec::new())
        );
        assert_eq!(rig.world.pending_commands(other), 6);
        assert!(settled(&heard).is_empty());
        let again = named(
            rig.world
                .save(other, library.catalog(), &Derived::default()),
        )?;
        assert_eq!(again, saved);
        rig.world.advance(other, 0.0, None);
        let at_once: &[_] = match order {
            DeliveryOrder::StrictFifo => &[],
            DeliveryOrder::ReadyFirst => &ready,
        };
        assert_eq!(settled(&heard), at_once);
        rig.world.advance(other, 1.9, None);
        assert_eq!(settled(&heard), at_once);
        rig.world.advance(other, 0.2, None);
        let all: Vec<_> = match order {
            DeliveryOrder::StrictFifo => delayed.iter().chain(&ready).copied().collect(),
            DeliveryOrder::ReadyFirst => ready.iter().chain(&delayed).copied().collect(),
        };
        assert_eq!(settled(&heard), all);
        rig.world.advance(other, 5.0, None);
        assert_eq!(settled(&heard), all);
        assert_eq!(rig.world.pending_commands(other), 0);
    }
    Ok(())
}

/// Queues one command of its own the first time it hears of an effect, and tries to run it.
struct Eager(Cell<bool>, TagId);

impl Listener for Eager {
    fn notify(&self, world: &mut World, entity: EntityId, notice: &Notice) {
        if matches!(notice, Notice::EffectAdded(_)) && !self.0.replace(true) {
            let said = Command::SelfEvent {
                tag: self.1,
                magnitude: 1.0,
            };
            assert!(world.enqueue(entity, said).is_ok());
            assert_eq!(world.flush_commands(entity), 0);
        }
    }
}

#[test]
fn what_is_queued_while_restoring_goes_behind_the_saved_commands() -> Outcome {
    let (mut rig, library) = busy()?;
    let aura = granted(&rig.world, rig.actor, "Shout")?;
    named(rig.world.enqueue(rig.actor, activation(aura)))?;
    let saved = named(
        rig.world
            .save(rig.actor, library.catalog(), &Derived::default()),
    )?;
    let other = spawn(&mut rig.world)?;
    let heard = Rc::new(Heard::default());
    rig.world
        .listen(other, heard.clone())
        .ok_or(Fail::Missing)?;
    rig.world
        .listen(other, Rc::new(Eager(Cell::new(false), rig.tags.marked)))
        .ok_or(Fail::Missing)?;
    assert_eq!(
        rig.world.restore(other, library.catalog(), &saved),
        Ok(Vec::new())
    );
    assert_eq!(rig.world.flush_commands(other), 2);
    let ran = [
        (CommandKind::Activate, CommandStatus::Succeeded),
        (CommandKind::SelfEvent, CommandStatus::Succeeded),
    ];
    assert_eq!(settled(&heard), ran);
    Ok(())
}

/// The cues told of as `wanted`, with their handles.
fn told(heard: &Heard, wanted: CuePhase) -> Vec<(Option<CueHandle>, CueParams)> {
    heard
        .0
        .borrow()
        .iter()
        .filter_map(|notice| match notice {
            Notice::DirectCue {
                phase,
                handle,
                params,
            } if *phase == wanted => Some((*handle, (**params).clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_lasting_cue_started_by_hand_is_added_once_and_can_be_removed() -> Outcome {
    let (mut rig, library) = busy()?;
    let actor = rig.actor;
    let rage = |world: &World, entity| {
        world.effects(entity).iter().find_map(|active| {
            (active.spec().definition.id == DefinitionId::from_path("Rage"))
                .then(|| active.handle())
                .flatten()
        })
    };
    let mut params = CueParams::for_target(
        rig.tags.marked,
        Some(Actor::Entity(actor)),
        Some(actor),
        3.0,
    )
    .at([1.0, 2.0, 3.0]);
    params.matched_tag = Some(rig.tags.marked);
    params.source_tags = vec![rig.tags.stunned];
    params.target_tags = vec![rig.tags.burning];
    params.hit = Some(TargetHit::on(actor));
    params.stack_count = 4;
    params.effect = rage(&rig.world, actor);
    rig.world.execute_cue(actor, params.clone());
    let old = rig
        .world
        .add_cue(actor, params.clone())
        .ok_or(Fail::Missing)?;
    let saved = named(
        rig.world
            .save(actor, library.catalog(), &Derived::default()),
    )?;
    let other = spawn(&mut rig.world)?;
    let heard = Rc::new(Heard::default());
    rig.world
        .listen(other, heard.clone())
        .ok_or(Fail::Missing)?;
    assert_eq!(
        rig.world.restore(other, library.catalog(), &saved),
        Ok(Vec::new())
    );
    let listed: Vec<_> = rig
        .world
        .added_cues(other)
        .map(|(handle, held)| (Some(handle), held.clone()))
        .collect();
    params.instigator = Some(Actor::Entity(other));
    params.target = Some(other);
    params.hit = Some(TargetHit::on(other));
    params.effect = rage(&rig.world, other);
    let new = listed
        .first()
        .and_then(|held| held.0)
        .ok_or(Fail::Missing)?;
    assert_eq!(listed, [(Some(new), params)]);
    assert_eq!(told(&heard, CuePhase::Add), listed);
    assert!(told(&heard, CuePhase::Execute).is_empty());
    let again = named(
        rig.world
            .save(other, library.catalog(), &Derived::default()),
    )?;
    assert_eq!(again, saved);
    assert!(!rig.world.remove_cue(other, old));
    assert!(rig.world.remove_cue(other, new));
    assert_eq!(rig.world.added_cues(other).count(), 0);
    assert_eq!(told(&heard, CuePhase::Remove).len(), 1);
    Ok(())
}

#[test]
fn what_cannot_be_written_refuses_the_save_and_changes_nothing() -> Outcome {
    let (mut rig, library) = busy()?;
    let actor = rig.actor;
    let other = spawn(&mut rig.world)?;
    let before = reading(&rig.world, actor)?;
    let tag = rig.tags.marked;
    let shout = Rc::clone(library.find_ability("Shout").ok_or(Fail::Missing)?);
    let worn = named(rig.world.grant(actor, &shout, GrantOptions::default()))?;
    let mut derived = Derived::default();
    derived.ability(worn);
    let dash = granted(&rig.world, actor, "Dash")?;
    let from_object = ActivationContext {
        effect: Some(EffectContext::from(Actor::Object(9))),
        event: None,
    };
    let mut from_other = EventData::new(tag);
    from_other.instigator = Some(other);
    let mut endless = EventData::new(tag);
    endless.magnitude = f64::INFINITY;
    let commands = [
        Command::Activate {
            handle: dash,
            context: from_object,
        },
        Command::Event(from_other),
        Command::Event(endless),
        Command::Cancel {
            handle: dash,
            activation: ActivationId::new(1),
        },
        Command::TargetData {
            handle: dash,
            activation: ActivationId::new(1),
            data: Rc::default(),
        },
        activation(worn),
    ];
    for command in commands {
        let sequence = named(rig.world.enqueue(actor, command))?;
        let refused = rig.world.save(actor, library.catalog(), &derived);
        assert_eq!(refused, Err(SaveError::UnsavedCommand(sequence)));
        assert_eq!(rig.world.pending_commands(actor), 1);
        rig.world.cancel_commands(actor);
    }
    let object = CueParams::for_target(tag, Some(Actor::Object(9)), None, 1.0);
    let elsewhere = CueParams::for_target(tag, None, Some(other), 1.0);
    for params in [object, elsewhere] {
        let cue = rig.world.add_cue(actor, params).ok_or(Fail::Missing)?;
        let refused = rig.world.save(actor, library.catalog(), &derived);
        assert_eq!(refused, Err(SaveError::UnsavedCue(cue)));
        assert!(rig.world.remove_cue(actor, cue));
    }
    named(
        rig.world
            .remove_ability(worn, RemovalPolicy::CancelImmediately),
    )?;
    assert_eq!(reading(&rig.world, actor)?, before);
    Ok(())
}

/// A component binds its body as the avatar, so what the entity does names it.
#[test]
fn the_bound_avatar_is_saved_as_whatever_body_is_bound_at_restore() -> Outcome {
    let (mut rig, library) = busy()?;
    let actor = rig.actor;
    let tag = rig.tags.marked;
    let body = |id| ActorInfo::new(Some(Actor::Object(id)), None, None);
    named(rig.world.bind_actor(actor, body(7)))?;
    let from = Some(Actor::Object(7));
    let mut params = CueParams::for_target(tag, from, None, 1.0);
    params.causer = from;
    params.source_object = from;
    params.hit = Some(TargetHit {
        collider: from,
        entity: Some(actor),
        place: None,
    });
    rig.world.add_cue(actor, params).ok_or(Fail::Missing)?;
    let context = ActivationContext {
        effect: Some(EffectContext::from(Actor::Object(7))),
        event: None,
    };
    let handle = granted(&rig.world, actor, "Dash")?;
    named(
        rig.world
            .enqueue(actor, Command::Activate { handle, context }),
    )?;
    let saved = named(
        rig.world
            .save(actor, library.catalog(), &Derived::default()),
    )?;
    // Another body, and none: then it is what an entity with no body acts from.
    for bound in [Some(8), None] {
        let other = spawn(&mut rig.world)?;
        if let Some(id) = bound {
            named(rig.world.bind_actor(other, body(id)))?;
        }
        assert_eq!(
            rig.world.restore(other, library.catalog(), &saved),
            Ok(Vec::new())
        );
        let found = Some(bound.map_or(Actor::Entity(other), Actor::Object));
        let (_, told) = rig.world.added_cues(other).next().ok_or(Fail::Missing)?;
        let named_in_it = [told.instigator, told.causer, told.source_object];
        assert_eq!(named_in_it, [found; 3]);
        assert_eq!(told.hit.and_then(|hit| hit.collider), found);
        assert_eq!(rig.world.pending_commands(other), 1);
    }
    // Any other object of the running game is still refused.
    let foreign = CueParams::for_target(tag, Some(Actor::Object(9)), None, 1.0);
    let cue = rig.world.add_cue(actor, foreign).ok_or(Fail::Missing)?;
    let refused = rig
        .world
        .save(actor, library.catalog(), &Derived::default());
    assert_eq!(refused, Err(SaveError::UnsavedCue(cue)));
    Ok(())
}

#[test]
fn a_record_of_the_first_version_restores() -> Outcome {
    let (mut rig, library) = busy()?;
    // Two holds of a tag, no effects, one base value and no abilities.
    let mut writer = Writer::new(u32::from_le_bytes(*b"GAS1"), 1);
    writer.u16(1);
    named(writer.bytes(b"State.Stunned"))?;
    writer.u32(2);
    writer.u16(0);
    writer.u16(1);
    named(writer.bytes(b"Health"))?;
    writer.u64(70.0_f64.to_bits());
    writer.u16(0);
    let saved = named(writer.finish())?;
    let cue = CueParams::new(rig.tags.marked);
    rig.world.add_cue(rig.actor, cue).ok_or(Fail::Missing)?;
    let catalog = library.catalog();
    assert_eq!(
        rig.world.restore(rig.actor, catalog, &saved),
        Ok(Vec::new())
    );
    let tags = rig.world.tags(rig.actor).ok_or(Fail::Missing)?;
    assert_eq!(tags.count_exact(rig.tags.stunned), 2);
    let attributes = rig.world.attributes(rig.actor).ok_or(Fail::Missing)?;
    assert_eq!(attributes.base(HEALTH), Some(70.0));
    assert_eq!(rig.world.added_cues(rig.actor).count(), 0);
    assert_eq!(rig.world.pending_commands(rig.actor), 0);
    Ok(())
}

#[test]
fn what_the_game_removed_is_left_out_and_named() -> Outcome {
    let (mut rig, library) = busy()?;
    let mut writer = Writer::new(u32::from_le_bytes(*b"GAS1"), 1);
    writer.u16(2);
    for tag in ["State.Gone", "State.Stunned"] {
        named(writer.bytes(tag.as_bytes()))?;
        writer.u32(1);
    }
    writer.u16(0);
    writer.u16(2);
    for (name, value) in [("Stamina", 5.0_f64), ("Health", 70.0)] {
        named(writer.bytes(name.as_bytes()))?;
        writer.u64(value.to_bits());
    }
    writer.u16(0);
    let old = named(writer.finish())?;
    let restored = rig.world.restore(rig.actor, library.catalog(), &old);
    let gone = vec!["tag State.Gone".to_owned(), "attribute Stamina".to_owned()];
    assert_eq!(restored, Ok(gone));
    let attributes = rig.world.attributes(rig.actor).ok_or(Fail::Missing)?;
    assert_eq!(attributes.base(HEALTH), Some(70.0));
    let tags = rig.world.tags(rig.actor).ok_or(Fail::Missing)?;
    assert_eq!(tags.count_exact(rig.tags.stunned), 1);

    // An attribute an effect in force modifies, removed with the effect still there.
    let (mut rig, library) = busy()?;
    let saved = named(
        rig.world
            .save(rig.actor, library.catalog(), &Derived::default()),
    )?;
    let mut catalog = Catalog::default();
    for (name, id) in [("Health", HEALTH), ("Attack", ATTACK), ("Mana", MANA)] {
        named(catalog.attribute(name, id))?;
    }
    for (name, id) in [("Defense", DEFENSE), ("MaxMana", MAX_MANA)] {
        named(catalog.attribute(name, id))?;
    }
    let restored = rig.world.restore(rig.actor, &catalog, &saved);
    assert_eq!(restored, Ok(vec!["attribute MaxHealth".to_owned()]));
    assert_eq!(rig.world.effects(rig.actor).len(), 5);
    Ok(())
}

#[test]
fn a_refused_record_changes_nothing() -> Outcome {
    let (mut rig, library) = busy()?;
    let saved = named(
        rig.world
            .save(rig.actor, library.catalog(), &Derived::default()),
    )?;
    rig.world.add_tag(rig.actor, rig.tags.burning);
    let before = reading(&rig.world, rig.actor)?;
    let catalog = library.catalog();
    let cut = saved.get(..saved.len() - 1).ok_or(Fail::Missing)?;
    let refused = rig.world.restore(rig.actor, catalog, cut);
    assert_eq!(refused, Err(RestoreError::Record(SnapshotError::Truncated)));
    let refused = rig.world.restore(rig.actor, &Catalog::default(), &saved);
    assert_eq!(refused, Err(RestoreError::UnknownName));
    let mut damaged = saved.clone();
    *damaged.last_mut().ok_or(Fail::Missing)? ^= 1;
    let refused = rig.world.restore(rig.actor, catalog, &damaged);
    assert_eq!(refused, Err(RestoreError::Record(SnapshotError::Damaged)));
    assert_eq!(reading(&rig.world, rig.actor)?, before);
    Ok(())
}
