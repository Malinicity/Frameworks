//! An entity written to a record and put on another one.

use crate::abilities::{Script, ability};
use crate::attributes::fixture::{ATTACK, DEFENSE, HEALTH, MANA, MAX_HEALTH, MAX_MANA};
use crate::world::fixture::{
    Fail, Heard, Outcome, Rig, add, close, infinite, lasting, periodic, rig, spawn, stacked,
};
use gas_core::effects::{
    AbilityGrant, Component, CueBinding, CueKind, EffectDefinition, GrantRemoval,
};
use gas_core::identity::{AttributeId, DefinitionId, EntityId};
use gas_core::library::Library;
use gas_core::net::Catalog;
use gas_core::tags::TagId;
use gas_core::world::{
    AbilityDefinition, Derived, GrantOptions, GrantSource, Listener, Notice, RestoreError, World,
};
use snapshot::SnapshotError;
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
    assert_eq!(rig.world.restore(other, library.catalog(), &saved), Ok(()));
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
    assert_eq!(rig.world.restore(other, library.catalog(), &saved), Ok(()));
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
    assert_eq!(rig.world.restore(other, library.catalog(), &saved), Ok(()));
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
    assert_eq!(rig.world.restore(other, library.catalog(), &saved), Ok(()));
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
    assert_eq!(rig.world.restore(other, library.catalog(), &saved), Ok(()));
    assert!(rig.world.effects(other).is_empty());
    assert_eq!(rig.world.abilities(other).count(), 0);
    let tags = rig.world.tags(other).ok_or(Fail::Missing)?;
    assert_eq!(tags.tags().count(), 0);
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
