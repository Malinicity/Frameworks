//! The whole chain on one owner: a dialogue offers a quest, ore is brought in,
//! the turn-in pays a sword, the sword is worn and taken off with another buff
//! active all along, and every core is saved and read back.
#![cfg(feature = "quest")]

use dialogue_core::bridge::{Keys, Stage};
use dialogue_core::run::Cx;
use dialogue_core::{
    Action, Choice, ChoiceSet, ChoiceState, DialogueId, Flow, Input, Library, Memory, Prompt,
    ReadView, Script, Segment, Session, SpeakerId, StateId, Step,
};
use gas_core::attributes::{
    AttributeDeclaration, AttributeRef, AttributeRules, ModifierOp, SetDefinition, SetId,
};
use gas_core::effects::{DurationPolicy, EffectDefinition, Modifier};
use gas_core::identity::{AttributeId, EntityId};
use gas_core::magnitudes::{Magnitude, Scalable};
use gas_core::signals::Origin;
use gas_core::tags::{TagDeclarations, TagId, TagQuery, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{EntitySetup, Limits, World, WorldConfig};
use inventory_core::equipment::{Equipment, Kit, Kits};
use inventory_core::{
    CatalogBuilder, Grid, Inventory, ItemProtoId, ItemPrototype, Mass, Need, Rules, SlotId,
    SlotSet, StateSchema,
};
use quest_core::gas::Bridge;
use quest_core::reward::{Reward, Rewards};
use quest_core::{
    Abandon, BookBuilder, Goal, LevelKey, Mode, ObjectiveDef, QuestDef, QuestId, QuestLog,
    QuestState, RewardId,
};
use std::rc::Rc;

const STRENGTH: AttributeId = AttributeId::new(0);
const ORE: ItemProtoId = ItemProtoId(0);
const SWORD: ItemProtoId = ItemProtoId(1);
const ORE_LEVEL: LevelKey = LevelKey(0);
const SMITH: DialogueId = DialogueId(0);

static HELLO: [Segment; 1] = [Segment::Plain("Bring me three ore.")];
static YES: [Segment; 1] = [Segment::Plain("I will.")];
static OFFER: [Choice; 1] = [Choice {
    text: &YES,
    disabled_text: None,
}];

struct Smith;

impl Script for Smith {
    fn hash(&self) -> u64 {
        1
    }

    fn restore_prompt(&self, at: StateId, resume: StateId, masks: (u16, u16)) -> Option<Prompt> {
        match (at.0, resume.0) {
            (0, 1) if masks == (0, 0) => Some(Prompt::Line {
                speaker: SpeakerId(1),
                portrait: 0,
                text: &HELLO,
                voice: None,
            }),
            (1, 2) => ChoiceSet::restored(&OFFER, masks.0, masks.1).map(Prompt::Choices),
            _ => None,
        }
    }

    fn advance(&self, cx: &mut Cx<'_>, input: Input) -> Step {
        match (cx.session.state().0, input) {
            (0, _) => {
                cx.session.goto(StateId(1));
                Step::Prompt(Prompt::Line {
                    speaker: SpeakerId(1),
                    portrait: 0,
                    text: &HELLO,
                    voice: None,
                })
            }
            (1, _) => {
                let Some(mut set) = ChoiceSet::new(&OFFER) else {
                    return Step::End;
                };
                // The offer is closed once the quest has been taken.
                let open = cx.view.quest_state(0) == QuestState::Available as u8;
                set.set(
                    0,
                    if open {
                        ChoiceState::Enabled
                    } else {
                        ChoiceState::Hidden
                    },
                );
                cx.session.goto(StateId(2));
                Step::Prompt(Prompt::Choices(set))
            }
            (2, Input::Choose(0)) => {
                cx.act(Action::StartQuest(0));
                Step::End
            }
            _ => Step::End,
        }
    }
}

struct Town;

impl Library for Town {
    fn script(&self, id: DialogueId) -> Option<&dyn Script> {
        (id == SMITH).then_some(&Smith as &dyn Script)
    }
}

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

#[derive(Debug)]
struct Plain;

impl AttributeRules for Plain {}

fn adds(amount: f64) -> Rc<EffectDefinition> {
    let mut effect = EffectDefinition::new(DurationPolicy::Infinite);
    effect.modifiers = vec![Modifier {
        attribute: AttributeRef {
            set: None,
            attribute: STRENGTH,
        },
        operation: ModifierOp::Add,
        magnitude: Magnitude::Scalable(Scalable::flat(amount)),
        channel: 0,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }];
    Rc::new(effect)
}

struct Hero {
    world: World,
    owner: EntityId,
    bag: Inventory,
    log: QuestLog,
    keys: Keys,
    kits: Kits,
    rewards: Rewards,
    shiny: TagId,
}

fn hero() -> Option<Hero> {
    let mut declared = TagDeclarations::default();
    declared.add("Gear.Shiny").ok()?;
    let mut table = TagTable::build(&declared).ok()?;
    let shiny = table.intern("Gear.Shiny").ok()?;
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(Still),
    })
    .ok()?;
    let set = SetDefinition {
        name: SetId::new(0),
        attributes: vec![AttributeDeclaration {
            id: STRENGTH,
            base: 10.0,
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
    let item = |max_stack, slots| ItemPrototype {
        size: (1, 1),
        mass: Mass(100),
        max_stack,
        slots,
        fills: u8::from(max_stack == 1),
        state: StateSchema::none(),
    };
    let mut builder = CatalogBuilder::new();
    builder.add(item(10, SlotSet::default())).ok()?;
    builder.add(item(1, SlotSet::of(&[SlotId::new(0)?]))).ok()?;
    let items = builder.build().with_schema(5);
    let items = items.with_item_names(&[("Ore", ORE), ("Sword", SWORD)]);
    let items = items.ok()?.with_slot_names(&[("Hand", SlotId::new(0)?)]);
    let bag = Inventory::new(
        Rc::new(items.ok()?),
        Rules {
            grid: Some(Grid {
                width: 4,
                height: 1,
                may_turn: false,
            }),
            capacity: None,
            max_items: 4,
        },
    )?;
    let mut kits = Kits::new();
    kits.set(
        SWORD,
        Kit {
            source: Rc::from("sword"),
            requirement: TagQuery::default(),
            tags: vec![shiny],
            abilities: Vec::new(),
            effects: vec![adds(5.0)],
            state_tags: Vec::new(),
            consume: None,
        },
    );
    let mut rewards = Rewards::new();
    rewards.add(Reward {
        take: vec![Need {
            proto: ORE,
            count: 3,
        }],
        give: vec![bag.offer(SWORD, 1)?],
        effects: Vec::new(),
        tags: Vec::new(),
        abilities: Vec::new(),
        source: Rc::from("smith"),
        events: Vec::new(),
    })?;
    let mut book = BookBuilder::new();
    book.add(QuestDef {
        requires: Vec::new(),
        objectives: vec![ObjectiveDef {
            goal: Goal::Level {
                key: ORE_LEVEL,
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
        reward: Some(RewardId(0)),
    })
    .ok()?;
    let book = book.build().ok()?.with_schema(6);
    let book = book.with_quest_names(&[("Forge", QuestId(0))]).ok()?;
    let book = book.with_objective_names(&[(QuestId(0), &["Ore"])]).ok()?;
    let book = book.with_level_names(&[("Ore", ORE_LEVEL)]).ok()?;
    let log = QuestLog::new(Rc::new(book));
    Some(Hero {
        world,
        owner,
        bag,
        log,
        keys: Keys::default(),
        kits,
        rewards,
        shiny,
    })
}

fn strength(hero: &Hero) -> Option<f64> {
    hero.world.attributes(hero.owner)?.current(STRENGTH)
}

struct Reads<'a>(&'a QuestLog);

impl ReadView for Reads<'_> {
    fn has_tag(&self, _: u32) -> bool {
        false
    }
    fn item_count(&self, _: u32) -> i64 {
        0
    }
    fn attribute(&self, _: u32) -> f64 {
        0.0
    }
    fn quest_ready(&self, key: u32) -> bool {
        self.0.state(QuestId(key)) == Some(quest_core::QuestState::Active)
            && self.0.ready(QuestId(key))
    }
    fn quest_state(&self, key: u32) -> u8 {
        self.0.state(QuestId(key)).map_or(0, |state| state as u8)
    }
}

#[test]
fn a_dialogue_offers_a_quest_and_the_chain_pays_wears_and_saves() {
    let Some(mut hero) = hero() else {
        panic!("hero");
    };
    let mut memory = Memory::new(0, &[(SMITH, 3)]).with_schema(7);
    let mut session = Session::new(SMITH, StateId(0));
    let mut actions = Vec::new();
    for input in [Input::Continue, Input::Continue, Input::Choose(0)] {
        let flow = session.advance(&Town, &mut memory, &Reads(&hero.log), &mut actions, input);
        assert!(flow.is_ok());
    }
    assert!(session.is_over());
    let Hero {
        world,
        owner,
        bag,
        log,
        keys,
        ..
    } = &mut hero;
    let mut stage = Stage {
        world,
        owner: *owner,
        keys,
        inventory: Some(bag),
        quests: Some(log),
    };
    for action in actions.drain(..) {
        assert_eq!(stage.perform(action), Ok(()));
    }
    assert_eq!(hero.log.state(QuestId(0)), Some(QuestState::Active));
    // A second visit no longer offers the quest.
    let mut again = Session::new(SMITH, StateId(0));
    let _ = again.advance(
        &Town,
        &mut memory,
        &Reads(&hero.log),
        &mut actions,
        Input::Continue,
    );
    let flow = again.advance(
        &Town,
        &mut memory,
        &Reads(&hero.log),
        &mut actions,
        Input::Continue,
    );
    let Ok(Flow::Suspended(Prompt::Choices(set))) = flow else {
        panic!("choices");
    };
    assert_eq!(set.visible().count(), 0);
    // Ore comes in; the quest follows the bag.
    let Some(offer) = hero.bag.offer(ORE, 3) else {
        panic!("offer");
    };
    assert!(hero.bag.add_units(offer).is_ok());
    Bridge::sync_items(&mut hero.log, &hero.bag, &[(ORE, ORE_LEVEL)]);
    assert!(hero.log.ready(QuestId(0)));
    // One turn-in: ore taken, sword given, quest completed.
    let Hero {
        world,
        owner,
        bag,
        log,
        rewards,
        ..
    } = &mut hero;
    let done = log.turn_in(QuestId(0), |reward| {
        let Some(id) = reward else {
            return Err(());
        };
        rewards
            .pay(id, Origin(1), world, *owner, Some(bag))
            .map(drop)
            .map_err(drop)
    });
    assert!(done.is_ok());
    assert_eq!((hero.bag.count_of(ORE), hero.bag.count_of(SWORD)), (0, 1));
    assert_eq!(hero.log.state(QuestId(0)), Some(QuestState::Completed));
    // Another buff is on the whole time; the sword comes and goes around it.
    let Hero { world, owner, .. } = &mut hero;
    let mut buff = world.make_spec(Some(*owner), &adds(1.0), 1.0);
    assert!(world.apply_spec(*owner, &mut buff).is_ok());
    assert_eq!(strength(&hero), Some(11.0));
    let Some(sword) = hero.bag.iter().next().map(|(id, _)| id) else {
        panic!("sword");
    };
    let Some(hand) = SlotId::new(0) else {
        panic!("slot");
    };
    let mut gear = Equipment::new(hero.owner);
    let Hero {
        world, bag, kits, ..
    } = &mut hero;
    assert!(
        gear.equip(world, bag, sword, SlotSet::of(&[hand]), kits)
            .is_ok()
    );
    assert_eq!(strength(&hero), Some(16.0));
    assert_eq!(
        hero.world
            .tags(hero.owner)
            .map(|held| held.count(hero.shiny)),
        Some(1)
    );
    let before = (hero.log.to_bytes().ok(), hero.bag.to_bytes().ok());
    let Hero { world, bag, .. } = &mut hero;
    assert!(gear.unequip(world, bag, hand).is_ok());
    assert_eq!(strength(&hero), Some(11.0));
    assert_eq!(
        hero.world
            .tags(hero.owner)
            .map(|held| held.count(hero.shiny)),
        Some(0)
    );
    // Saved and read back, the chain reads the same.
    let (Some(log_bytes), Some(bag_bytes)) = (hero.log.to_bytes().ok(), hero.bag.to_bytes().ok())
    else {
        panic!("snapshots");
    };
    assert_eq!(before.0.as_deref(), Some(&log_bytes[..]));
    let back_log = QuestLog::from_bytes(Rc::clone(hero.log.book()), &log_bytes);
    let back_bag =
        Inventory::from_bytes(Rc::clone(hero.bag.catalog()), *hero.bag.rules(), &bag_bytes);
    assert!(back_log.is_ok() && back_bag.is_ok());
    assert_eq!(
        back_log.map(|log| log.state(QuestId(0))).ok().flatten(),
        Some(QuestState::Completed)
    );
    assert_eq!(back_bag.map(|bag| bag.count_of(SWORD)).ok(), Some(1));
}

#[test]
fn a_dialogue_finds_a_quest_ready_only_while_it_waits_to_be_turned_in() {
    let Some(mut hero) = hero() else {
        panic!("hero");
    };
    let ready = |hero: &Hero| {
        let reads = dialogue_core::bridge::Reads {
            world: &hero.world,
            owner: hero.owner,
            keys: &hero.keys,
            inventory: Some(&hero.bag),
            quests: Some(&hero.log),
        };
        reads.quest_ready(0)
    };
    assert!(!ready(&hero), "not taken");
    assert_eq!(hero.log.accept(QuestId(0)), Ok(()));
    assert!(!ready(&hero), "taken, nothing done");
    hero.log.set_level(ORE_LEVEL, 3);
    assert!(ready(&hero), "every objective done");
    assert_eq!(hero.log.turn_in(QuestId(0), |_| Ok::<(), ()>(())), Ok(()));
    assert!(!ready(&hero), "turned in: the objectives stay done");
}
