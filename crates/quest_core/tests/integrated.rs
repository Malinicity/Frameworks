//! Quests against a real `gas_core` world and an `inventory_core` bag.
#![cfg(feature = "inventory")]

use gas_core::attributes::{
    AttributeDeclaration, AttributeRef, AttributeRules, ModifierOp, SetDefinition, SetId,
};
use gas_core::effects::{DurationPolicy, EffectDefinition, Modifier};
use gas_core::identity::{AttributeId, EntityId};
use gas_core::magnitudes::{Magnitude, Scalable};
use gas_core::signals::{EventData, Origin};
use gas_core::tags::{TagDeclarations, TagId, TagQuery, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{EntitySetup, Limits, World, WorldConfig};
use inventory_core::{
    Catalog, CatalogBuilder, Grid, Inventory, ItemProtoId, ItemPrototype, Mass, Need, Rules,
    SlotSet, StateSchema,
};
use quest_core::gas::{Bridge, QuestListener};
use quest_core::reward::{Reward, RewardRefusal, Rewards};
use quest_core::{
    Abandon, BookBuilder, Goal, LevelKey, Mode, ObjectiveDef, ObjectiveId, QuestDef, QuestId,
    QuestLog, QuestState, TurnInError,
};
use std::cell::RefCell;
use std::rc::Rc;

const HEALTH: AttributeId = AttributeId::new(0);
const HERB: ItemProtoId = ItemProtoId(0);
const SWORD: ItemProtoId = ItemProtoId(1);
const HERBS: LevelKey = LevelKey(0);
const FAME: LevelKey = LevelKey(1);
const ORIGIN: Origin = Origin(1);

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

#[derive(Debug)]
struct Plain;

impl AttributeRules for Plain {}

struct Scene {
    world: World,
    owner: EntityId,
    bag: Inventory,
    log: Rc<RefCell<QuestLog>>,
    rewards: Rewards,
    bridge: Bridge,
    kill: TagId,
    wolf: TagId,
    marked: TagId,
}

fn catalog() -> Option<Rc<Catalog>> {
    let mut builder = CatalogBuilder::new();
    let item = |max_stack| ItemPrototype {
        size: (1, 1),
        mass: Mass(100),
        max_stack,
        slots: SlotSet::default(),
        fills: 0,
        state: StateSchema::none(),
    };
    builder.add(item(10)).ok()?;
    builder.add(item(1)).ok()?;
    let catalog = builder.build().with_schema(5);
    let catalog = catalog.with_item_names(&[("Herb", HERB), ("Sword", SWORD)]);
    Some(Rc::new(catalog.ok()?))
}

fn scene(bag_cells: u8) -> Option<Scene> {
    let mut declared = TagDeclarations::default();
    for name in ["Event.Kill", "Event.Kill.Wolf", "Quest.Marked"] {
        declared.add(name).ok()?;
    }
    let mut table = TagTable::build(&declared).ok()?;
    let (kill, wolf, marked) = (
        table.intern("Event.Kill").ok()?,
        table.intern("Event.Kill.Wolf").ok()?,
        table.intern("Quest.Marked").ok()?,
    );
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(Still),
    })
    .ok()?;
    let set = SetDefinition {
        name: SetId::new(0),
        attributes: vec![AttributeDeclaration {
            id: HEALTH,
            base: 50.0,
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
    let mut heal = EffectDefinition::new(DurationPolicy::Instant);
    heal.modifiers = vec![Modifier {
        attribute: AttributeRef {
            set: None,
            attribute: HEALTH,
        },
        operation: ModifierOp::Add,
        magnitude: Magnitude::Scalable(Scalable::flat(10.0)),
        channel: 0,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }];
    let bag = Inventory::new(
        catalog()?,
        Rules {
            grid: Some(Grid {
                width: bag_cells,
                height: 1,
                may_turn: false,
            }),
            capacity: None,
            max_items: 8,
        },
    )?;
    let mut paying = Rewards::new();
    paying.add(Reward {
        take: vec![Need {
            proto: HERB,
            count: 3,
        }],
        give: vec![bag.offer(SWORD, 1)?],
        effects: vec![Rc::new(heal)],
        tags: vec![marked],
        abilities: Vec::new(),
        source: Rc::from("quest"),
        events: vec![EventData::new(kill)],
    })?;
    let objective = |goal| ObjectiveDef {
        goal,
        target: 2,
        optional: false,
        hidden: false,
    };
    let mut book = BookBuilder::new();
    book.add(QuestDef {
        requires: Vec::new(),
        objectives: vec![
            objective(Goal::Event(Bridge::event_key(kill))),
            ObjectiveDef {
                target: 3,
                ..objective(Goal::Level {
                    key: HERBS,
                    latch: false,
                })
            },
        ],
        mode: Mode::All,
        fail_when: Vec::new(),
        time_limit: None,
        abandon: Abandon::Reset,
        repeat_after: None,
        reward: Some(quest_core::RewardId(0)),
    })
    .ok()?;
    let book = book.build().ok()?.with_schema(6);
    let book = book.with_quest_names(&[("Hunt", QuestId(0))]).ok()?;
    let book = book.with_objective_names(&[(QuestId(0), &["Wolves", "Herbs"])]);
    let book = book
        .ok()?
        .with_level_names(&[("Herbs", HERBS), ("Fame", FAME)]);
    let log = Rc::new(RefCell::new(QuestLog::new(Rc::new(book.ok()?))));
    let mut bridge = Bridge::new(ORIGIN);
    bridge.watch_attribute(HEALTH, FAME);
    world.listen(
        owner,
        Rc::new(QuestListener::new(Rc::clone(&log), bridge.clone())),
    );
    Some(Scene {
        world,
        owner,
        bag,
        log,
        rewards: paying,
        bridge,
        kill,
        wolf,
        marked,
    })
}

fn check(body: impl FnOnce() -> Option<()>) {
    assert_eq!(body(), Some(()));
}

fn quest() -> QuestId {
    QuestId(0)
}

#[test]
fn an_event_counts_for_the_tags_above_it_and_only_while_active() {
    check(|| {
        let mut scene = scene(8)?;
        let (wolf, kill) = (scene.wolf, scene.kill);
        let send =
            |scene: &mut Scene, tag| scene.world.send_event(scene.owner, EventData::new(tag));
        assert!(send(&mut scene, wolf));
        assert_eq!(
            scene.log.borrow().progress(quest(), ObjectiveId(0)),
            Some(0)
        );
        scene.log.borrow_mut().accept(quest()).ok()?;
        assert!(send(&mut scene, wolf));
        assert_eq!(
            scene.log.borrow().progress(quest(), ObjectiveId(0)),
            Some(1)
        );
        assert!(send(&mut scene, kill));
        assert_eq!(
            scene.log.borrow().progress(quest(), ObjectiveId(0)),
            Some(2)
        );
        Some(())
    });
}

#[test]
fn item_objective_follows_the_inventory() {
    check(|| {
        let mut scene = scene(8)?;
        scene.log.borrow_mut().accept(quest()).ok()?;
        let items = [(HERB, HERBS)];
        let offer = scene.bag.offer(HERB, 4)?;
        scene.bag.add_units(offer).ok()?;
        Bridge::sync_items(&mut scene.log.borrow_mut(), &scene.bag, &items);
        assert_eq!(
            scene.log.borrow().progress(quest(), ObjectiveId(1)),
            Some(3)
        );
        let stack = scene.bag.iter().next()?.0;
        scene.bag.take(stack, 3).ok()?;
        Bridge::sync_items(&mut scene.log.borrow_mut(), &scene.bag, &items);
        assert_eq!(
            scene.log.borrow().progress(quest(), ObjectiveId(1)),
            Some(1)
        );
        Some(())
    });
}

#[test]
fn turn_in_is_all_or_nothing_and_rewards_do_not_feed_their_own_quest() {
    check(|| {
        let mut scene = scene(1)?;
        scene.log.borrow_mut().accept(quest()).ok()?;
        let offer = scene.bag.offer(HERB, 3)?;
        scene.bag.add_units(offer).ok()?;
        let items = [(HERB, HERBS)];
        Bridge::sync_items(&mut scene.log.borrow_mut(), &scene.bag, &items);
        scene
            .world
            .send_event(scene.owner, EventData::new(scene.kill));
        scene
            .world
            .send_event(scene.owner, EventData::new(scene.kill));
        assert!(scene.log.borrow().ready(quest()));
        // The bag has one cell: taking three herbs frees it, so the sword fits. Fill it first.
        let before_payment = scene.log.borrow().to_bytes().ok()?;
        let held = scene.bag.to_bytes().ok()?;
        let Scene {
            world,
            owner,
            bag,
            rewards,
            bridge,
            log: handle,
            ..
        } = &mut scene;
        let mut log = handle.borrow_mut();
        let refusal = log.turn_in(quest(), |reward| {
            let id = reward.ok_or(RewardRefusal::Unknown)?;
            rewards
                .pay(id, bridge.origin(), world, *owner, Some(bag))
                .map(drop)
        });
        drop(log);
        assert_eq!(refusal, Ok(()));
        assert_eq!(
            scene.log.borrow().state(quest()),
            Some(QuestState::Completed)
        );
        assert_eq!(
            (scene.bag.count_of(HERB), scene.bag.count_of(SWORD)),
            (0, 1)
        );
        assert_eq!(scene.world.tags(scene.owner)?.count(scene.marked), 1);
        assert_eq!(
            scene.world.attributes(scene.owner)?.current(HEALTH),
            Some(60.0)
        );
        let _ = held;
        // A journal saved before the hand-in would let the quest pay twice: it is not taken.
        let older =
            QuestLog::from_bytes(Rc::clone(scene.log.borrow().book()), &before_payment).ok()?;
        assert!(scene.log.borrow().delivered(quest()));
        assert!(scene.log.borrow().would_repay(&older));
        assert!(!older.would_repay(&scene.log.borrow()));
        Some(())
    });
}

#[test]
fn a_refused_reward_changes_nothing() {
    check(|| {
        let mut scene = scene(8)?;
        scene.log.borrow_mut().accept(quest()).ok()?;
        // No herbs held: the reward takes three, so the inventory refuses.
        scene.log.borrow_mut().set_level(HERBS, 3);
        scene
            .world
            .send_event(scene.owner, EventData::new(scene.kill));
        scene
            .world
            .send_event(scene.owner, EventData::new(scene.kill));
        assert!(scene.log.borrow().ready(quest()));
        let before = (
            scene.bag.to_bytes().ok()?,
            scene.log.borrow().to_bytes().ok()?,
        );
        let Scene {
            world,
            owner,
            bag,
            rewards,
            bridge,
            log: handle,
            ..
        } = &mut scene;
        let mut log = handle.borrow_mut();
        let outcome = log.turn_in(quest(), |reward| {
            let id = reward.ok_or(RewardRefusal::Unknown)?;
            rewards
                .pay(id, bridge.origin(), world, *owner, Some(bag))
                .map(drop)
        });
        drop(log);
        assert!(matches!(
            outcome,
            Err(TurnInError::Refused(RewardRefusal::Inventory(_)))
        ));
        assert_eq!(
            (
                scene.bag.to_bytes().ok()?,
                scene.log.borrow().to_bytes().ok()?
            ),
            before
        );
        assert_eq!(scene.world.tags(scene.owner)?.count(scene.marked), 0);
        Some(())
    });
}

#[test]
fn attribute_levels_follow_the_owner() {
    check(|| {
        let scene = scene(8)?;
        let mut bridge = Bridge::new(ORIGIN);
        bridge.watch_attribute(HEALTH, HERBS);
        bridge.sync(&mut scene.log.borrow_mut(), &scene.world, scene.owner);
        assert_eq!(scene.log.borrow().level(HERBS), 50);
        Some(())
    });
}
