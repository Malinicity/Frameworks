//! A reward refused at its last step leaves everything as it was, and an event that cannot be
//! sent after a payment stays visible without a second payment.
#![cfg(feature = "inventory")]

use gas_core::attributes::{
    AttributeDeclaration, AttributeRef, AttributeRules, ModifierOp, SetDefinition, SetId,
};
use gas_core::effects::{Component, DurationPolicy, EffectDefinition, Modifier, StackingType};
use gas_core::identity::{AttributeId, EntityId};
use gas_core::magnitudes::{Magnitude, Scalable};
use gas_core::signals::{EventData, Origin};
use gas_core::tags::{Operator, TagDeclarations, TagId, TagQuery, TagQueryExpression, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, EntitySetup, Flow, Limits, Listener, Notice, World,
    WorldConfig,
};
use inventory_core::{
    CatalogBuilder, Grid, Inventory, ItemProtoId, ItemPrototype, Mass, Need, Rules, SlotSet,
    StateSchema,
};
use quest_core::reward::{Paid, Reward, RewardRefusal, Rewards};
use quest_core::{
    Abandon, BookBuilder, Goal, LevelKey, Mode, ObjectiveDef, QuestDef, QuestId, QuestLog,
    QuestState, TurnInError,
};
use std::cell::Cell;
use std::rc::Rc;

const HEALTH: AttributeId = AttributeId::new(0);
const HERB: ItemProtoId = ItemProtoId(0);
const SWORD: ItemProtoId = ItemProtoId(1);
const HERBS: LevelKey = LevelKey(0);
const QUEST: QuestId = QuestId(0);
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

struct Idle;

impl Ability for Idle {
    fn activate(&self, _: &mut AbilityCx<'_>) -> Flow {
        Flow::Returned
    }
}

/// Counts what the owner was told, and can take the owner away at the first event.
#[derive(Default)]
struct Heard {
    granted: Cell<u32>,
    events: Cell<u32>,
    leaves: Cell<bool>,
}

impl Listener for Heard {
    fn notify(&self, world: &mut World, owner: EntityId, notice: &Notice) {
        match notice {
            Notice::AbilityGranted(_) => self.granted.set(self.granted.get() + 1),
            Notice::GameplayEvent(_) => {
                self.events.set(self.events.get() + 1);
                if self.leaves.get() {
                    let gone = world.dispose(owner);
                    assert!(gone.is_ok());
                }
            }
            _ => {}
        }
    }
}

struct Scene {
    world: World,
    owner: EntityId,
    bag: Inventory,
    log: QuestLog,
    heard: Rc<Heard>,
    marked: TagId,
    absent: TagId,
    done: TagId,
}

fn modifier(amount: f64) -> Modifier {
    Modifier {
        attribute: AttributeRef {
            set: None,
            attribute: HEALTH,
        },
        operation: ModifierOp::Add,
        magnitude: Magnitude::Scalable(Scalable::flat(amount)),
        channel: 0,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }
}

fn lasting(amount: f64) -> EffectDefinition {
    let mut effect = EffectDefinition::new(DurationPolicy::Infinite);
    effect.modifiers = vec![modifier(amount)];
    effect
}

fn scene() -> Option<Scene> {
    let mut declared = TagDeclarations::default();
    for name in ["Quest.Marked", "Quest.Absent", "Quest.Done"] {
        declared.add(name).ok()?;
    }
    let mut table = TagTable::build(&declared).ok()?;
    let (marked, absent, done) = (
        table.intern("Quest.Marked").ok()?,
        table.intern("Quest.Absent").ok()?,
        table.intern("Quest.Done").ok()?,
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
    let heard = Rc::new(Heard::default());
    world.listen(owner, Rc::clone(&heard) as Rc<dyn Listener>)?;

    let mut catalog = CatalogBuilder::new();
    for max_stack in [10, 1] {
        catalog
            .add(ItemPrototype {
                size: (1, 1),
                mass: Mass(100),
                max_stack,
                slots: SlotSet::default(),
                fills: 0,
                state: StateSchema::none(),
            })
            .ok()?;
    }
    let catalog = catalog.build().with_schema(5);
    let catalog = catalog.with_item_names(&[("Herb", HERB), ("Sword", SWORD)]);
    let mut bag = Inventory::new(
        Rc::new(catalog.ok()?),
        Rules {
            grid: Some(Grid {
                width: 4,
                height: 1,
                may_turn: false,
            }),
            capacity: None,
            max_items: 8,
        },
    )?;
    let herbs = bag.offer(HERB, 5)?;
    bag.add_units(herbs).ok()?;

    let mut book = BookBuilder::new();
    book.add(QuestDef {
        requires: Vec::new(),
        objectives: vec![ObjectiveDef {
            goal: Goal::Level {
                key: HERBS,
                latch: false,
            },
            target: 3,
            optional: false,
            hidden: false,
        }],
        mode: Mode::All,
        fail_when: Vec::new(),
        time_limit: None,
        abandon: Abandon::Reset,
        repeat_after: None,
        reward: Some(quest_core::RewardId(0)),
    })
    .ok()?;
    let book = book.build().ok()?.with_schema(6);
    let book = book.with_quest_names(&[("Gather", QUEST)]).ok()?;
    let book = book.with_objective_names(&[(QUEST, &["Herbs"])]).ok()?;
    let book = book.with_level_names(&[("Herbs", HERBS)]).ok()?;
    let mut log = QuestLog::new(Rc::new(book));
    log.accept(QUEST).ok()?;
    log.set_level(HERBS, 3);
    Some(Scene {
        world,
        owner,
        bag,
        log,
        heard,
        marked,
        absent,
        done,
    })
}

/// Takes three herbs for a sword, a mark, an ability, `effects` and two events.
fn reward(scene: &Scene, effects: Vec<EffectDefinition>) -> Option<Rewards> {
    let mut rewards = Rewards::new();
    rewards.add(Reward {
        take: vec![Need {
            proto: HERB,
            count: 3,
        }],
        give: vec![scene.bag.offer(SWORD, 1)?],
        effects: effects.into_iter().map(Rc::new).collect(),
        tags: vec![scene.marked],
        abilities: vec![Rc::new(AbilityDefinition::new(Rc::new(|| {
            Some(Box::new(Idle) as Box<dyn Ability>)
        })))],
        source: Rc::from("quest"),
        events: vec![EventData::new(scene.done), EventData::new(scene.done)],
    })?;
    Some(rewards)
}

fn turn_in(scene: &mut Scene, rewards: &Rewards) -> Result<Paid, TurnInError<RewardRefusal>> {
    let Scene {
        world,
        owner,
        bag,
        log,
        ..
    } = scene;
    let mut paid = Paid { events_lost: 0 };
    log.turn_in(QUEST, |id| {
        let id = id.ok_or(RewardRefusal::Unknown)?;
        paid = rewards.pay(id, ORIGIN, world, *owner, Some(bag))?;
        Ok(())
    })?;
    Ok(paid)
}

/// Everything a refused payment must leave alone.
#[derive(Debug, PartialEq)]
struct Held {
    bag: Vec<u8>,
    log: Vec<u8>,
    health: f64,
    marked: u32,
    abilities: usize,
    effects: usize,
    stacks: u32,
    remaining: f64,
}

fn held(scene: &Scene) -> Option<Held> {
    let effects = scene.world.effects(scene.owner);
    let stack = effects.first()?;
    Some(Held {
        bag: scene.bag.to_bytes().ok()?,
        log: scene.log.to_bytes().ok()?,
        health: scene.world.attributes(scene.owner)?.current(HEALTH)?,
        marked: scene.world.tags(scene.owner)?.count(scene.marked),
        abilities: scene.world.abilities(scene.owner).count(),
        effects: effects.len(),
        stacks: stack.stack_count(),
        remaining: stack.time_remaining(),
    })
}

#[test]
fn a_late_refusal_leaves_the_bag_the_quest_the_stack_and_its_time() {
    let run = || {
        let mut scene = scene()?;
        // A stack of two that has already run for a while.
        let mut buff = EffectDefinition::new(DurationPolicy::Duration);
        buff.duration = 30.0;
        buff.stacking.kind = StackingType::AggregateByTarget;
        buff.modifiers = vec![modifier(5.0)];
        let buff = Rc::new(buff);
        for _ in 0..2 {
            let mut spec = scene.world.make_spec(Some(scene.owner), &buff, 1.0);
            assert!(scene.world.apply_spec(scene.owner, &mut spec).is_ok());
        }
        assert!(scene.world.advance(scene.owner, 4.0, None));
        let mut refused = lasting(1.0);
        refused.components.push(Component::Requirements {
            application: TagQuery::new(TagQueryExpression {
                operator: Operator::AllOf,
                tags: vec![scene.absent],
                expressions: Vec::new(),
            }),
            ongoing: TagQuery::default(),
            removal: TagQuery::default(),
        });
        let rewards = reward(&scene, vec![lasting(7.0), refused])?;
        let before = held(&scene)?;
        assert_eq!((before.stacks, before.remaining), (2, 26.0));
        assert_eq!(
            turn_in(&mut scene, &rewards),
            Err(TurnInError::Refused(RewardRefusal::Refused))
        );
        // The refusal came after the ability was granted, and no event was sent.
        assert_eq!(
            (scene.heard.granted.get(), scene.heard.events.get()),
            (1, 0)
        );
        assert_eq!(held(&scene)?, before);
        assert_eq!(scene.log.state(QUEST), Some(QuestState::Active));
        Some(())
    };
    assert_eq!(run(), Some(()));
}

#[test]
fn a_lost_event_is_told_and_the_reward_is_not_paid_again() {
    let run = || {
        let mut scene = scene()?;
        let rewards = reward(&scene, vec![lasting(7.0)])?;
        // The owner leaves when it hears the first event: the second cannot be sent.
        scene.heard.leaves.set(true);
        assert_eq!(turn_in(&mut scene, &rewards), Ok(Paid { events_lost: 1 }));
        assert_eq!(scene.heard.events.get(), 1);
        assert_eq!(scene.log.state(QUEST), Some(QuestState::Completed));
        assert!(scene.log.delivered(QUEST));
        let paid = (scene.bag.count_of(HERB), scene.bag.count_of(SWORD));
        assert_eq!(paid, (2, 1));
        assert_eq!(turn_in(&mut scene, &rewards), Err(TurnInError::NotReady));
        assert_eq!((scene.bag.count_of(HERB), scene.bag.count_of(SWORD)), paid);
        Some(())
    };
    assert_eq!(run(), Some(()));
}

/// A reward that moves no items: a mark and nothing else.
fn mark_only(scene: &Scene) -> Option<Rewards> {
    let mut rewards = Rewards::new();
    rewards.add(Reward {
        take: Vec::new(),
        give: Vec::new(),
        effects: Vec::new(),
        tags: vec![scene.marked],
        abilities: Vec::new(),
        source: Rc::from("quest"),
        events: Vec::new(),
    })?;
    Some(rewards)
}

#[test]
fn only_a_reward_that_moves_items_asks_for_an_inventory() {
    let run = || {
        let mut scene = scene()?;
        let moving = reward(&scene, Vec::new())?;
        let marked = |scene: &Scene| Some(scene.world.tags(scene.owner)?.count(scene.marked));
        let paid = moving.pay(
            quest_core::RewardId(0),
            ORIGIN,
            &mut scene.world,
            scene.owner,
            None,
        );
        assert_eq!(paid, Err(RewardRefusal::NoInventory));
        assert_eq!(marked(&scene)?, 0);
        assert_eq!(scene.heard.granted.get(), 0);
        let paid = mark_only(&scene)?.pay(
            quest_core::RewardId(0),
            ORIGIN,
            &mut scene.world,
            scene.owner,
            None,
        );
        assert_eq!(paid, Ok(Paid { events_lost: 0 }));
        assert_eq!(marked(&scene)?, 1);
        Some(())
    };
    assert_eq!(run(), Some(()));
}

#[test]
fn a_quest_stands_without_an_inventory_when_it_counts_and_moves_no_items() {
    let run = || {
        let scene = scene()?;
        let (moving, plain) = (reward(&scene, Vec::new())?, mark_only(&scene)?);
        let book = scene.log.book();
        // The level of the quest follows herbs, or is a number of the game.
        let herbs = [(HERB, HERBS)];
        assert!(plain.needs_inventory(book, &herbs, QUEST));
        assert!(moving.needs_inventory(book, &[], QUEST));
        assert!(!plain.needs_inventory(book, &[], QUEST));
        assert!(plain.stands_without_inventory(&scene.log, &[]));
        assert!(!moving.stands_without_inventory(&scene.log, &[]));
        assert!(!plain.stands_without_inventory(&scene.log, &herbs));
        // Nothing counted and nothing under way: there is no inventory to miss.
        let mut fresh = QuestLog::new(Rc::clone(book));
        assert!(moving.stands_without_inventory(&fresh, &herbs));
        fresh.accept(QUEST).ok()?;
        assert!(!plain.stands_without_inventory(&fresh, &herbs));
        Some(())
    };
    assert_eq!(run(), Some(()));
}
