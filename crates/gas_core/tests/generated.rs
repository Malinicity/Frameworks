//! The ability the compiler writes for a row that needs a target, run against the core: what
//! each activation costs, applies and tells.

#[allow(dead_code)]
mod strike {
    include!("../../compiler/tests/golden/strike.rs");
}

use gas_core::effects::{
    AbilityGrant, Component, DurationPolicy, EffectContext, EffectDefinition, EffectQuery,
    EffectSpec, GrantRemoval,
};
use gas_core::identity::{AbilityHandle, DefinitionId, EntityId};
use gas_core::library::Library;
use gas_core::signals::EventData;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{
    ActivationContext, ActivationError, EntitySetup, GrantOptions, Limits, Listener, Notice, World,
    WorldConfig,
};
use std::cell::RefCell;
use std::rc::Rc;

type Outcome = Result<(), Box<dyn std::error::Error>>;

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.5
    }
}

#[derive(Default)]
struct Heard(RefCell<Vec<Notice>>);

impl Listener for Heard {
    fn notify(&self, _: &mut World, _: EntityId, notice: &Notice) {
        self.0.borrow_mut().push(notice.clone());
    }
}

struct Rig {
    world: World,
    caster: EntityId,
    foe: EntityId,
    strike: AbilityHandle,
    library: Library,
    heard: Rc<Heard>,
}

fn rig() -> Result<Rig, Box<dyn std::error::Error>> {
    let mut declarations = TagDeclarations::default();
    strike::tags(&mut declarations).ok_or("tags")?;
    let table = TagTable::build(&declarations).ok().ok_or("table")?;
    let mut library = Library::default();
    strike::declare(&mut library, &table).ok_or("declare")?;
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(Still),
    })
    .ok()
    .ok_or("world")?;
    let setup = EntitySetup {
        sets: vec![library.find_set("Attribute").ok_or("set")?.clone()],
        ..EntitySetup::default()
    };
    let caster = world.spawn(&setup).ok().ok_or("caster")?;
    let foe = world.spawn(&setup).ok().ok_or("foe")?;
    let definition = Rc::clone(library.find_ability("Strike").ok_or("ability")?);
    let strike = world
        .grant(caster, &definition, GrantOptions::default())
        .ok()
        .ok_or("grant")?;
    let heard = Rc::new(Heard::default());
    world.listen(caster, heard.clone()).ok_or("listen")?;
    Ok(Rig {
        world,
        caster,
        foe,
        strike,
        library,
        heard,
    })
}

/// What one activation left: cost, cooldown, effect, signals and cues.
#[derive(Debug, PartialEq)]
struct Seen {
    mana: f64,
    cooldown: f64,
    /// The health of the target, none once it is gone.
    health: Option<f64>,
    activated: usize,
    committed: usize,
    refused: usize,
    cues: usize,
}

impl Rig {
    fn activate(&mut self, target: Option<EntityId>) -> Result<(), ActivationError> {
        let context = match (target, self.world.table().find("Event.Strike")) {
            (Some(id), Some(tag)) => {
                let mut event = EventData::new(tag);
                event.target = Some(id);
                ActivationContext::from_event(event)
            }
            _ => ActivationContext::default(),
        };
        self.world.try_activate(self.strike, context).map(|_| ())
    }

    fn seen(&self) -> Result<Seen, Box<dyn std::error::Error>> {
        let heard = self.heard.0.borrow();
        let count = |wanted: fn(&Notice) -> bool| heard.iter().filter(|held| wanted(held)).count();
        let mana = self.world.attributes(self.caster).ok_or("caster")?;
        let health = self.world.attributes(self.foe);
        Ok(Seen {
            mana: mana.current(strike::MANA).ok_or("mana")?,
            cooldown: self.world.cooldown(self.strike).seconds_remaining,
            health: health.and_then(|held| held.current(strike::HEALTH)),
            activated: count(|held| matches!(held, Notice::AbilityActivated { .. })),
            committed: count(|held| matches!(held, Notice::AbilityCommitted { .. })),
            refused: count(|held| matches!(held, Notice::ActivationFailed { .. })),
            cues: count(|held| matches!(held, Notice::DirectCue { .. })),
        })
    }
}

/// Nothing was paid, started or shown; only the refusal was told.
fn unpaid(health: Option<f64>) -> Seen {
    Seen {
        mana: 50.0,
        cooldown: 0.0,
        health,
        activated: 0,
        committed: 0,
        refused: 1,
        cues: 0,
    }
}

#[test]
fn an_ability_of_its_owner_needs_no_event() -> Outcome {
    let mut rig = rig()?;
    let definition = Rc::clone(rig.library.find_ability("Mend").ok_or("ability")?);
    let mend = rig
        .world
        .grant(rig.caster, &definition, GrantOptions::default())
        .ok()
        .ok_or("grant")?;
    let done = rig.world.try_activate(mend, ActivationContext::default());
    assert!(done.is_ok());
    let health = |who| {
        rig.world
            .attributes(who)
            .and_then(|held| held.current(strike::HEALTH))
    };
    assert_eq!(health(rig.caster), Some(75.0));
    assert_eq!(health(rig.foe), Some(100.0));
    Ok(())
}

/// Bolt lists three costs and three cooldowns: the level of the grant picks the entry, and a
/// level past the last one holds it.
#[test]
fn a_grant_pays_and_cools_down_as_its_level_says() -> Outcome {
    for (level, paid, seconds) in [
        (1.0, 8.0, 1.4),
        (2.0, 12.0, 1.5),
        (3.0, 16.0, 1.6),
        (7.0, 16.0, 1.6),
    ] {
        let mut rig = rig()?;
        let definition = Rc::clone(rig.library.find_ability("Bolt").ok_or("ability")?);
        let options = GrantOptions {
            level,
            ..GrantOptions::default()
        };
        let bolt = rig
            .world
            .grant(rig.caster, &definition, options)
            .ok()
            .ok_or("grant")?;
        // One point short of the price of this level.
        assert!(
            rig.world
                .set_base(rig.caster, strike::MANA, paid - 1.0)
                .is_ok()
        );
        assert!(rig.world.can_activate(bolt).is_err(), "level {level}");
        assert!(rig.world.set_base(rig.caster, strike::MANA, paid).is_ok());
        let done = rig.world.try_activate(bolt, ActivationContext::default());
        assert!(done.is_ok(), "level {level}");
        let left = rig.world.attributes(rig.caster).ok_or("caster")?;
        assert_eq!(left.current(strike::MANA), Some(0.0), "level {level}");
        let held = rig.world.cooldown(bolt);
        // Exactly the number of the table, as a flat column gives it.
        assert_eq!(
            (held.duration, held.seconds_remaining),
            (seconds, seconds),
            "level {level}"
        );
    }
    Ok(())
}

/// A rank is an effect that grants the ability, applied at a level: taking it away and
/// applying it higher raises the price, and the cooldown that runs stays.
#[test]
fn applying_the_granting_effect_higher_raises_the_rank() -> Outcome {
    let mut rig = rig()?;
    let definition = Rc::clone(rig.library.find_ability("Bolt").ok_or("ability")?);
    rig.world.define_ability(definition);
    let mut learn = EffectDefinition::new(DurationPolicy::Infinite);
    learn
        .components
        .push(Component::GrantAbilities(vec![AbilityGrant {
            ability: DefinitionId::from_path("Bolt").ok_or("id")?,
            level: None,
            input: None,
            removal: GrantRemoval::CancelAndRemove,
        }]));
    let learn = Rc::new(learn);
    let bolt = |world: &World, caster| {
        world.abilities(caster).find(|&handle| {
            world
                .ability(handle)
                .is_some_and(|grant| grant.definition.name == "Bolt")
        })
    };
    let learned = rig.world.apply(rig.caster, None, &learn, 1.0);
    let learned = learned.handle.ok_or("learned")?;
    let first = bolt(&rig.world, rig.caster).ok_or("first rank")?;
    let done = rig.world.try_activate(first, ActivationContext::default());
    assert!(done.is_ok());
    assert!(rig.world.remove_effect(learned, None).is_ok());
    assert!(bolt(&rig.world, rig.caster).is_none());
    let learned = rig.world.apply(rig.caster, None, &learn, 2.0);
    assert!(learned.handle.is_some());
    let second = bolt(&rig.world, rig.caster).ok_or("second rank")?;
    // The cooldown of the first rank still runs.
    assert!(rig.world.can_activate(second).is_err());
    assert_eq!(rig.world.cooldown(second).duration, 1.4);
    assert!(rig.world.advance(rig.caster, 1.4, None));
    let done = rig.world.try_activate(second, ActivationContext::default());
    assert!(done.is_ok());
    let left = rig.world.attributes(rig.caster).ok_or("caster")?;
    assert_eq!(left.current(strike::MANA), Some(50.0 - 8.0 - 12.0));
    assert_eq!(rig.world.cooldown(second).duration, 1.5);
    Ok(())
}

#[test]
fn without_an_event_nothing_is_paid() -> Outcome {
    let mut rig = rig()?;
    assert_eq!(rig.activate(None), Err(ActivationError::MissingTarget));
    assert_eq!(rig.seen()?, unpaid(Some(100.0)));
    Ok(())
}

#[test]
fn a_target_that_is_gone_is_not_paid_for() -> Outcome {
    let mut rig = rig()?;
    let gone = rig.foe;
    rig.world.dispose(gone).ok().ok_or("dispose")?;
    assert_eq!(
        rig.activate(Some(gone)),
        Err(ActivationError::MissingTarget)
    );
    assert_eq!(rig.seen()?, unpaid(None));
    Ok(())
}

#[test]
fn a_target_is_paid_for_once_and_the_effect_and_cues_follow() -> Outcome {
    let mut rig = rig()?;
    assert_eq!(rig.activate(Some(rig.foe)), Ok(()));
    let paid = Seen {
        mana: 30.0,
        cooldown: 2.0,
        health: Some(75.0),
        activated: 1,
        committed: 1,
        refused: 0,
        cues: 2,
    };
    assert_eq!(rig.seen()?, paid);
    // Cooling down: refused, and nothing is charged or shown a second time.
    assert!(rig.activate(Some(rig.foe)).is_err());
    assert_eq!(rig.seen()?, Seen { refused: 1, ..paid });
    Ok(())
}

#[test]
fn an_immune_target_is_paid_for_and_shows_no_cue_of_success() -> Outcome {
    let mut rig = rig()?;
    let mut ward = EffectDefinition::new(DurationPolicy::Infinite);
    ward.components.push(Component::Immunity(EffectQuery {
        modified_attribute: Some(strike::HEALTH),
        ..EffectQuery::default()
    }));
    let mut spec = EffectSpec::new(Rc::new(ward), EffectContext::default(), 1.0);
    let held = rig.world.apply_spec(rig.foe, &mut spec);
    assert!(held.handle.is_some(), "the ward is held: {:?}", held.status);
    assert!(rig.library.find_effect("Damage").is_some());
    // Admitted and committed: what refused it is the application, after the cost.
    assert_eq!(rig.activate(Some(rig.foe)), Ok(()));
    let seen = Seen {
        mana: 30.0,
        cooldown: 2.0,
        health: Some(100.0),
        activated: 1,
        committed: 1,
        refused: 0,
        cues: 0,
    };
    assert_eq!(rig.seen()?, seen);
    Ok(())
}
