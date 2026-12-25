//! A dialogue acts on other systems only through their gates.
#![cfg(feature = "quest")]

use dialogue_core::Action;
use dialogue_core::ReadView;
use dialogue_core::bridge::{Keys, Reads, Refusal, Stage};
use gas_core::attributes::{AttributeDeclaration, AttributeRules, SetDefinition, SetId};
use gas_core::identity::{AttributeId, EntityId};
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{EntitySetup, Limits, World, WorldConfig};
use inventory_core::{
    CatalogBuilder, Grid, Inventory, InventoryError, ItemPrototype, Mass, Rules, SlotSet,
    StateSchema,
};
use quest_core::{
    Abandon, BookBuilder, EventKey, Goal, Mode, ObjectiveDef, QuestDef, QuestLog, QuestState,
};
use std::rc::Rc;

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

#[derive(Debug)]
struct Plain;

impl AttributeRules for Plain {}

struct Rig {
    world: World,
    owner: EntityId,
    keys: Keys,
    bag: Inventory,
    log: QuestLog,
}

fn quest(requires: Vec<quest_core::Condition>) -> QuestDef {
    QuestDef {
        requires,
        objectives: vec![ObjectiveDef {
            goal: Goal::Event(EventKey(7)),
            target: 1,
            optional: false,
            hidden: false,
        }],
        mode: Mode::All,
        fail_when: Vec::new(),
        time_limit: None,
        abandon: Abandon::Reset,
        repeat_after: None,
        reward: None,
    }
}

fn rig() -> Option<Rig> {
    let mut declared = TagDeclarations::default();
    for name in ["Mood.Calm", "Mood.Angry"] {
        declared.add(name).ok()?;
    }
    let mut table = TagTable::build(&declared).ok()?;
    let keys = Keys {
        tags: vec![
            table.intern("Mood.Calm").ok()?,
            table.intern("Mood.Angry").ok()?,
        ],
        abilities: Vec::new(),
    };
    let mut world = World::new(WorldConfig {
        limits: Limits {
            tags: 1,
            ..Limits::default()
        },
        table,
        random: Box::new(Still),
    })
    .ok()?;
    let set = SetDefinition {
        name: SetId::new(0),
        attributes: vec![AttributeDeclaration {
            id: AttributeId::new(0),
            base: 12.0,
            meta: false,
        }],
        rules: Rc::new(Plain),
    };
    let owner = world
        .spawn(&EntitySetup {
            sets: vec![set.into()],
            ..EntitySetup::default()
        })
        .ok()?;
    let mut builder = CatalogBuilder::new();
    builder
        .add(ItemPrototype {
            size: (1, 1),
            mass: Mass(1),
            max_stack: 1,
            slots: SlotSet::default(),
            fills: 0,
            state: StateSchema::none(),
        })
        .ok()?;
    let bag = Inventory::new(
        Rc::new(builder.build()),
        Rules {
            grid: Some(Grid {
                width: 1,
                height: 1,
                may_turn: false,
            }),
            capacity: None,
            max_items: 1,
        },
    )?;
    let mut book = BookBuilder::new();
    book.add(quest(Vec::new())).ok()?;
    book.add(quest(vec![quest_core::Condition::Quest(
        quest_core::QuestId(0),
    )]))
    .ok()?;
    let log = QuestLog::new(Rc::new(book.build().ok()?));
    Some(Rig {
        world,
        owner,
        keys,
        bag,
        log,
    })
}

#[test]
fn actions_respect_the_gates() {
    let Some(mut rig) = rig() else {
        panic!("rig");
    };
    let mut stage = Stage {
        world: &mut rig.world,
        owner: rig.owner,
        keys: &rig.keys,
        inventory: Some(&mut rig.bag),
        quests: Some(&mut rig.log),
    };
    assert_eq!(stage.perform(Action::AddTag(0)), Ok(()));
    // The entity has room for one tag: the second is refused by the core.
    assert_eq!(stage.perform(Action::AddTag(1)), Err(Refusal::Refused));
    assert_eq!(stage.perform(Action::AddTag(9)), Err(Refusal::Unmapped));
    assert_eq!(
        stage.perform(Action::ActivateAbility(0)),
        Err(Refusal::Unmapped)
    );
    assert_eq!(stage.perform(Action::GiveItem { key: 0, count: 1 }), Ok(()));
    // The bag has one place: a second item is refused and the bag stays as it was.
    assert_eq!(
        stage.perform(Action::GiveItem { key: 0, count: 1 }),
        Err(Refusal::Inventory(InventoryError::Full))
    );
    assert_eq!(
        stage.perform(Action::TakeItem { key: 0, count: 2 }),
        Err(Refusal::Inventory(InventoryError::NotEnough))
    );
    // A quest that is still locked cannot be started by a dialogue.
    assert_eq!(stage.perform(Action::StartQuest(1)), Err(Refusal::Refused));
    assert_eq!(stage.perform(Action::StartQuest(0)), Ok(()));
    assert_eq!(stage.perform(Action::QuestEvent(7)), Ok(()));
    assert_eq!(rig.bag.count_of(inventory_core::ItemProtoId(0)), 1);
    assert_eq!(
        rig.log.state(quest_core::QuestId(0)),
        Some(QuestState::Active)
    );
    assert!(rig.log.ready(quest_core::QuestId(0)));
}

#[test]
fn reads_see_the_other_systems_without_changing_them() {
    let Some(mut rig) = rig() else {
        panic!("rig");
    };
    rig.world.add_tag(rig.owner, rig.keys.tags[0]);
    let reads = Reads {
        world: &rig.world,
        owner: rig.owner,
        keys: &rig.keys,
        inventory: Some(&rig.bag),
        quests: Some(&rig.log),
    };
    assert!(reads.has_tag(0) && !reads.has_tag(1) && !reads.has_tag(40));
    assert_eq!(reads.attribute(0), 12.0);
    assert_eq!(reads.item_count(0), 0);
    assert_eq!(reads.quest_state(0), QuestState::Available as u8);
    assert_eq!(reads.quest_state(1), QuestState::Locked as u8);
}

struct Idle;

impl gas_core::world::Ability for Idle {
    fn activate(&self, _: &mut gas_core::world::AbilityCx<'_>) -> gas_core::world::Flow {
        gas_core::world::Flow::Returned
    }
}

/// A key names the ability, and each actor is asked about the grant it holds itself.
#[test]
fn an_ability_key_activates_the_grant_of_its_own_actor_only() {
    let Some(mut rig) = rig() else {
        panic!("rig");
    };
    let definition = Rc::new(gas_core::world::AbilityDefinition::new(Rc::new(|| {
        Some(Box::new(Idle) as Box<dyn gas_core::world::Ability>)
    })));
    let Ok(other) = rig.world.spawn(&EntitySetup::default()) else {
        panic!("a second actor");
    };
    let Ok(handle) = rig.world.grant(
        rig.owner,
        &definition,
        gas_core::world::GrantOptions::default(),
    ) else {
        panic!("a grant");
    };
    rig.keys.abilities = vec![Rc::clone(&definition)];
    let owner = rig.owner;
    let act = |world: &mut World, who| {
        let mut stage = Stage {
            world,
            owner: who,
            keys: &rig.keys,
            inventory: None,
            quests: None,
        };
        stage.perform(Action::ActivateAbility(0))
    };
    assert_eq!(act(&mut rig.world, owner), Ok(()));
    // The other actor holds no grant of it: refused, and the first is not touched.
    assert_eq!(act(&mut rig.world, other), Err(Refusal::Refused));
    assert!(rig.world.ability(handle).is_some());
    // With a grant of its own each activates, and taking one away refuses that actor alone.
    let Ok(theirs) = rig
        .world
        .grant(other, &definition, gas_core::world::GrantOptions::default())
    else {
        panic!("a grant for the other actor");
    };
    assert_eq!(act(&mut rig.world, other), Ok(()));
    assert_eq!(act(&mut rig.world, owner), Ok(()));
    let taken = rig
        .world
        .remove_ability(theirs, gas_core::world::RemovalPolicy::CancelImmediately);
    assert!(taken.is_ok());
    assert_eq!(act(&mut rig.world, other), Err(Refusal::Refused));
    assert_eq!(act(&mut rig.world, owner), Ok(()));
    // Held twice, naming it means the first grant, as naming a class does in the original.
    let Ok(_) = rig
        .world
        .grant(owner, &definition, gas_core::world::GrantOptions::default())
    else {
        panic!("a second grant");
    };
    assert_eq!(act(&mut rig.world, owner), Ok(()));
}

/// A trade takes and gives as one exchange: what cannot be taken or does not fit changes nothing.
#[test]
fn a_trade_happens_whole_or_not_at_all() {
    let Some(mut rig) = rig() else {
        panic!("rig");
    };
    let trade = |count, give, units| Action::Trade {
        key: 0,
        count,
        give,
        units,
    };
    let mut stage = Stage {
        world: &mut rig.world,
        owner: rig.owner,
        keys: &rig.keys,
        inventory: Some(&mut rig.bag),
        quests: None,
    };
    // Nothing to take: refused, and nothing was given.
    assert_eq!(
        stage.perform(trade(1, 0, 1)),
        Err(Refusal::Inventory(InventoryError::NotEnough))
    );
    assert_eq!(stage.perform(Action::GiveItem { key: 0, count: 1 }), Ok(()));
    // The delivery does not fit: the taking is undone with it.
    assert!(matches!(
        stage.perform(trade(1, 0, 2)),
        Err(Refusal::Inventory(_))
    ));
    assert_eq!(stage.perform(trade(0, 0, 1)), Err(Refusal::Refused));
    assert_eq!(stage.perform(trade(1, 0, 0)), Err(Refusal::Refused));
    assert_eq!(stage.perform(trade(1, 9, 1)), Err(Refusal::Unmapped));
    assert_eq!(rig.bag.count_of(inventory_core::ItemProtoId(0)), 1);
    let mut stage = Stage {
        world: &mut rig.world,
        owner: rig.owner,
        keys: &rig.keys,
        inventory: Some(&mut rig.bag),
        quests: None,
    };
    assert_eq!(stage.perform(trade(1, 0, 1)), Ok(()));
    assert_eq!(rig.bag.count_of(inventory_core::ItemProtoId(0)), 1);
    let mut stage = Stage {
        world: &mut rig.world,
        owner: rig.owner,
        keys: &rig.keys,
        inventory: None,
        quests: None,
    };
    assert_eq!(stage.perform(trade(1, 0, 1)), Err(Refusal::Unmapped));
}

/// Keeps who the event it was activated with was aimed at.
struct Aimed(Rc<std::cell::Cell<Option<EntityId>>>);

impl gas_core::world::Ability for Aimed {
    fn activate(&self, cx: &mut gas_core::world::AbilityCx<'_>) -> gas_core::world::Flow {
        self.0.set(cx.event().and_then(|event| event.target));
        gas_core::world::Flow::Returned
    }
}

/// An aimed activation reaches the actor named, and nobody who is gone.
#[test]
fn an_aimed_activation_goes_to_the_actor_named_or_nowhere() {
    let Some(mut rig) = rig() else {
        panic!("rig");
    };
    let seen = Rc::new(std::cell::Cell::new(None));
    let keeps = Rc::clone(&seen);
    let mut definition = gas_core::world::AbilityDefinition::new(Rc::new(move || {
        Some(Box::new(Aimed(Rc::clone(&keeps))) as Box<dyn gas_core::world::Ability>)
    }));
    definition.requires_event_target = true;
    let definition = Rc::new(definition);
    let Ok(prey) = rig.world.spawn(&EntitySetup::default()) else {
        panic!("a second actor");
    };
    let held = rig.world.grant(
        rig.owner,
        &definition,
        gas_core::world::GrantOptions::default(),
    );
    assert!(held.is_ok());
    rig.keys.abilities = vec![definition];
    let mut stage = Stage {
        world: &mut rig.world,
        owner: rig.owner,
        keys: &rig.keys,
        inventory: None,
        quests: None,
    };
    // The plain action names nobody, so a targeted ability refuses it.
    assert_eq!(
        stage.perform(Action::ActivateAbility(0)),
        Err(Refusal::Refused)
    );
    assert_eq!(stage.aim(0, 9, prey), Err(Refusal::Unmapped));
    assert_eq!(stage.aim(1, 0, prey), Err(Refusal::Unmapped));
    assert_eq!(seen.get(), None);
    assert_eq!(stage.aim(0, 0, prey), Ok(()));
    assert_eq!(seen.get(), Some(prey));
    seen.set(None);
    assert!(stage.world.dispose(prey).is_ok());
    assert_eq!(stage.aim(0, 0, prey), Err(Refusal::Refused));
    assert_eq!(seen.get(), None);
}
