//! The words a game shows of its quests, and a quest counted and paid over more
//! than one inventory.

#![cfg(feature = "inventory")]

use gas_core::identity::EntityId;
use gas_core::signals::Origin;
use gas_core::tags::TagTable;
use gas_core::values::RandomSource;
use gas_core::world::{EntitySetup, Limits, World, WorldConfig};
use inventory_core::{
    CatalogBuilder, Inventory, InventoryError, ItemProtoId, ItemPrototype, Mass, Need, Rules,
    SlotSet, StateSchema,
};
use quest_core::gas::Bridge;
use quest_core::reward::{Reward, RewardRefusal, Rewards};
use quest_core::{
    Abandon, Book, BookBuilder, BookError, Goal, LevelKey, Mode, ObjectiveDef, ObjectiveId,
    QuestDef, QuestId, QuestLog, QuestText,
};
use std::rc::Rc;

const QUEST: QuestId = QuestId(0);
const HERBS: LevelKey = LevelKey(0);

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

fn book() -> Option<Book> {
    let mut book = BookBuilder::new();
    let asked = ObjectiveDef {
        goal: Goal::Level {
            key: HERBS,
            latch: false,
        },
        target: 5,
        optional: false,
        hidden: false,
    };
    book.add(QuestDef {
        requires: Vec::new(),
        objectives: vec![asked],
        mode: Mode::All,
        fail_when: Vec::new(),
        time_limit: None,
        abandon: Abandon::Reset,
        repeat_after: None,
        reward: None,
    })
    .ok()?;
    book.build().ok()
}

#[test]
fn a_book_keeps_the_words_of_its_quests() -> Result<(), BookError> {
    let Some(plain) = book() else {
        return Err(BookError::TooMany);
    };
    assert_eq!(plain.title(QUEST), "");
    assert_eq!(plain.objective_text(QUEST, ObjectiveId(0)), "");
    let text = QuestText {
        quest: QUEST,
        title: "Herbs",
        description: "The healer needs them.",
        objectives: &["Gather five"],
    };
    let shown = plain.clone().with_texts(&[text])?;
    assert_eq!(shown.title(QUEST), "Herbs");
    assert_eq!(shown.description(QUEST), "The healer needs them.");
    assert_eq!(shown.objective_text(QUEST, ObjectiveId(0)), "Gather five");
    assert_eq!(shown.objective_text(QUEST, ObjectiveId(1)), "");
    assert_eq!(shown.title(QuestId(1)), "");
    let short = QuestText {
        objectives: &[],
        ..text
    };
    let refused = plain.clone().with_texts(&[short]).err();
    assert_eq!(refused, Some(BookError::Objectives(QUEST)));
    let unknown = QuestText {
        quest: QuestId(1),
        ..text
    };
    let refused = plain.with_texts(&[unknown]).err();
    assert_eq!(refused, Some(BookError::UnknownQuest(QuestId(1))));
    Ok(())
}

struct Scene {
    world: World,
    owner: EntityId,
    bag: Inventory,
    stash: [Inventory; 2],
    herb: ItemProtoId,
    gem: ItemProtoId,
    relic: ItemProtoId,
}

impl Scene {
    fn counts(&self, proto: ItemProtoId) -> [u32; 3] {
        let [near, far] = &self.stash;
        [&self.bag, near, far].map(|held| held.count_of(proto))
    }
}

fn scene() -> Option<Scene> {
    let mut items = CatalogBuilder::new();
    let mut item = |max_stack| {
        items
            .add(ItemPrototype {
                size: (1, 1),
                mass: Mass(1),
                max_stack,
                slots: SlotSet::default(),
                fills: 0,
                state: StateSchema::none(),
            })
            .ok()
    };
    let (herb, gem, relic) = (item(10)?, item(1)?, item(1)?);
    let catalog = Rc::new(items.build());
    let rules = Rules {
        grid: None,
        capacity: None,
        max_items: 4,
    };
    let filled = |count| -> Option<Inventory> {
        let mut held = Inventory::new(Rc::clone(&catalog), rules)?;
        if count > 0 {
            held.add_units(held.offer(herb, count)?).ok()?;
        }
        Some(held)
    };
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table: TagTable::build(&Default::default()).ok()?,
        random: Box::new(Still),
    })
    .ok()?;
    let owner = world.spawn(&EntitySetup::default()).ok()?;
    Some(Scene {
        world,
        owner,
        bag: filled(2)?,
        stash: [filled(1)?, filled(4)?],
        herb,
        gem,
        relic,
    })
}

fn pay(scene: &mut Scene, reward: Reward) -> Result<(), RewardRefusal> {
    let mut rewards = Rewards::new();
    let id = rewards.add(reward).ok_or(RewardRefusal::Unknown)?;
    let Scene {
        world,
        owner,
        bag,
        stash,
        ..
    } = scene;
    rewards
        .pay_from(id, Origin(1), world, *owner, Some(bag), stash)
        .map(|_| ())
}

fn trade(scene: &Scene, take: u32, give: ItemProtoId, count: u32) -> Option<Reward> {
    Some(Reward {
        take: vec![Need {
            proto: scene.herb,
            count: take,
        }],
        give: vec![scene.bag.offer(give, count)?],
        effects: Vec::new(),
        tags: Vec::new(),
        abilities: Vec::new(),
        source: "trade".into(),
        events: Vec::new(),
    })
}

#[test]
fn a_level_counts_what_every_inventory_holds() {
    let (Some(scene), Some(book)) = (scene(), book()) else {
        panic!("no scene");
    };
    let mut log = QuestLog::new(Rc::new(book));
    assert!(log.accept(QUEST).is_ok());
    let herbs = [(scene.herb, HERBS)];
    Bridge::sync_items(&mut log, &scene.bag, &herbs);
    assert_eq!((log.level(HERBS), log.ready(QUEST)), (2, false));
    let [near, far] = &scene.stash;
    Bridge::sync_item_counts(&mut log, &herbs, |proto| {
        [&scene.bag, near, far]
            .map(|held| held.count_of(proto))
            .iter()
            .sum()
    });
    assert_eq!((log.level(HERBS), log.ready(QUEST)), (7, true));
}

#[test]
fn what_is_asked_comes_from_the_first_inventory_and_then_from_the_others()
-> Result<(), RewardRefusal> {
    let mut scene = scene().ok_or(RewardRefusal::Unknown)?;
    let reward = trade(&scene, 4, scene.gem, 1).ok_or(RewardRefusal::Unknown)?;
    pay(&mut scene, reward)?;
    assert_eq!(scene.counts(scene.herb), [0, 0, 3]);
    assert_eq!(scene.counts(scene.gem), [1, 0, 0]);
    Ok(())
}

#[test]
fn a_refused_payment_leaves_every_inventory_as_it_was() -> Result<(), RewardRefusal> {
    let mut scene = scene().ok_or(RewardRefusal::Unknown)?;
    // Too much is asked, or what is given does not fit after everything was taken.
    for (take, give, count, why) in [
        (8, scene.gem, 1, InventoryError::NotEnough),
        (5, scene.relic, 5, InventoryError::Full),
    ] {
        let reward = trade(&scene, take, give, count).ok_or(RewardRefusal::Unknown)?;
        let refused = pay(&mut scene, reward);
        assert_eq!(refused, Err(RewardRefusal::Inventory(why)));
        assert_eq!(scene.counts(scene.herb), [2, 1, 4]);
        assert_eq!(scene.counts(give), [0, 0, 0]);
    }
    // Two needs of one item do not claim the same units twice.
    let mut twice = trade(&scene, 3, scene.gem, 1).ok_or(RewardRefusal::Unknown)?;
    twice.take.extend(twice.take.clone());
    pay(&mut scene, twice)?;
    assert_eq!(scene.counts(scene.herb), [0, 0, 1]);
    Ok(())
}
