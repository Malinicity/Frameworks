//! The run where listeners ask and write back while the game is at work: from
//! the signals of the actor during a wear, a payment, a dialogue's actions, a
//! tick of a tree and the removal of a bag, and from the signals of the cores.

use crate::drive::tick;
use crate::{active, check, leaving, written};
use dialogue_core::bridge::Keys;
use dialogue_core::run::Cx;
use dialogue_core::{
    Action, DialogueId, Input, Library as Dialogues, Prompt, Script, Segment, SpeakerId, StateId,
    Step,
};
use gas_core::library::Library;
use gas_core::tags::{TagDeclarations, TagQuery, TagTable};
use gas_core::world::{Limits, World, WorldConfig};
use gas_godot::{AbilitySystemComponent, engine_stream, with_world};
use godot::classes::Node;
use godot::prelude::*;
use inventory_core::equipment::{Kit, Kits};
use inventory_core::{
    CatalogBuilder, ItemProtoId, ItemPrototype, Mass, Offer, Rules, SlotId, SlotSet, StateSchema,
};
use quest_core::reward::{Reward, Rewards};
use quest_core::{Abandon, BookBuilder, EventKey, Goal, Mode, ObjectiveDef, QuestDef, QuestId};
use rpg_godot::{Content, DialogueRunner, ItemBag, QuestJournal, Talk};
use states_godot::StateTreeRunner;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const YES: DialogueId = DialogueId(0);
static LINE: [Segment; 1] = [Segment::Plain("Yes.")];

/// Adds a tag, starts a quest and gives a key, then says one line.
struct Agree;

impl Script for Agree {
    fn hash(&self) -> u64 {
        11
    }

    fn advance(&self, cx: &mut Cx<'_>, _input: Input) -> Step {
        if cx.session.state().0 != 0 {
            return Step::End;
        }
        cx.act(Action::AddTag(0));
        cx.act(Action::StartQuest(1));
        cx.act(Action::GiveItem { key: 0, count: 1 });
        cx.session.goto(StateId(1));
        cx.presenting(StateId(0));
        Step::Prompt(Prompt::Line {
            speaker: SpeakerId(1),
            portrait: 0,
            text: &LINE,
            voice: None,
        })
    }

    fn restore_prompt(&self, _: StateId, _: StateId, _: (u16, u16)) -> Option<Prompt> {
        None
    }
}

struct Written;

impl Dialogues for Written {
    fn script(&self, id: DialogueId) -> Option<&dyn Script> {
        (id == YES).then_some(&Agree as &dyn Script)
    }
}

fn quest(event: u32, reward: Option<quest_core::RewardId>) -> QuestDef {
    QuestDef {
        requires: Vec::new(),
        objectives: vec![ObjectiveDef {
            goal: Goal::Event(EventKey(event)),
            target: 1,
            optional: false,
            hidden: false,
        }],
        mode: Mode::All,
        fail_when: Vec::new(),
        time_limit: None,
        abandon: Abandon::Forbidden,
        repeat_after: None,
        reward,
    }
}

/// A key that stacks, a ring that is worn, and a quest that pays a key and a tag.
fn content(table: &TagTable) -> Option<Content> {
    let finger = SlotId::new(0)?;
    let mut items = CatalogBuilder::new();
    let held = |max_stack, slots| {
        Some(ItemPrototype {
            size: (1, 1),
            mass: Mass(1),
            max_stack,
            slots,
            fills: 1,
            state: StateSchema::new(&[])?,
        })
    };
    items.add(held(10, SlotSet::default())?).ok()?;
    items.add(held(1, SlotSet::of(&[finger]))?).ok()?;
    let mut kits = Kits::new();
    let ring = Kit {
        source: "Ring".into(),
        requirement: TagQuery::default(),
        tags: vec![table.find("Worn.Ring")?],
        abilities: Vec::new(),
        effects: Vec::new(),
        state_tags: Vec::new(),
        consume: None,
    };
    kits.set(ItemProtoId(1), ring).then_some(())?;
    let mut rewards = Rewards::new();
    let paid = rewards.add(Reward {
        take: Vec::new(),
        give: vec![Offer {
            proto: ItemProtoId(0),
            count: 1,
            state: StateSchema::new(&[])?.defaults(),
        }],
        effects: Vec::new(),
        tags: vec![table.find("Paid.Errand")?],
        abilities: Vec::new(),
        source: "Errand".into(),
        events: Vec::new(),
    })?;
    let mut quests = BookBuilder::default();
    quests.add(quest(0, Some(paid))).ok()?;
    quests.add(quest(1, None)).ok()?;
    quests.add(quest(2, None)).ok()?;
    Some(Content {
        catalog: Rc::new(items.build()),
        rules: Rules {
            grid: None,
            capacity: None,
            max_items: 8,
        },
        items: vec![("Key", ItemProtoId(0)), ("Ring", ItemProtoId(1))],
        slots: vec![("Finger", finger)],
        kits,
        book: Rc::new(quests.build().ok()?),
        quests: vec![
            ("Errand", QuestId(0)),
            ("Chore", QuestId(1)),
            ("Later", QuestId(2)),
        ],
        events: vec![("Done", EventKey(0))],
        levels: Vec::new(),
        rewards,
        item_levels: Vec::new(),
        attribute_levels: Vec::new(),
        tag_levels: Vec::new(),
        scripts: Box::new(Written),
        talks: vec![Talk {
            name: "Agree",
            id: YES,
            entry: StateId(0),
        }],
        memory_vars: 0,
        memory_shape: vec![(YES, 2)],
        memory_schema: 1,
        keys: Keys {
            tags: vec![table.find("Said.Yes")?],
            abilities: Vec::new(),
        },
    })
}

pub(crate) fn install(mut tags: TagDeclarations) -> Option<()> {
    for tag in ["Worn.Ring", "Paid.Errand", "Said.Yes"] {
        tags.add(tag).ok()?;
    }
    let table = TagTable::build(&tags).ok()?;
    let content = content(&table)?;
    let world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(engine_stream()),
    })
    .ok()?;
    rpg_godot::install_game(world, Library::default(), content).ok()?;
    states_godot::install(written::TREES, written::QUERIES);
    Some(())
}

/// The nodes a listener reaches, asked by name as a graph asks them: a call
/// that cannot be answered says nothing.
#[derive(Clone)]
struct Reach {
    bag: Gd<Node>,
    journal: Gd<Node>,
    dialogue: Gd<Node>,
    said: Rc<RefCell<Vec<String>>>,
}

fn ask(node: &Gd<Node>, method: &str, arguments: &[Variant]) -> String {
    node.clone().call(method, arguments).to_string()
}

fn text(value: &str) -> Variant {
    GString::from(value).to_variant()
}

impl Reach {
    fn keys(&self) -> String {
        ask(&self.bag, "count_of", &[text("Key")])
    }

    fn errand(&self) -> String {
        ask(&self.journal, "quest_state", &[text("Errand")])
    }

    fn note(&self, parts: &[&str]) {
        let line = parts.join(" ");
        self.said.borrow_mut().push(line);
    }

    /// What was noted, printed so a failed check shows it.
    fn heard(&self, expected: &[&str]) -> bool {
        let said = std::mem::take(&mut *self.said.borrow_mut());
        let held = said == expected;
        if !held {
            godot::global::print(&[said.join(" | ").to_variant()]);
        }
        held
    }

    fn tag_added(&self, tag: &str) {
        let one = 1.to_variant();
        let add = || ask(&self.bag, "add_item", &[text("Key"), one.clone()]);
        match tag {
            "Worn.Ring" => {
                let rings = ask(&self.bag, "count_of", &[text("Ring")]);
                let worn = ask(&self.bag, "is_slot_worn", &[text("Finger")]);
                let saved = ask(&self.bag, "save_bytes", &[]);
                self.note(&["wearing", &rings, &worn, &saved, &add()]);
            }
            "Paid.Errand" => {
                let again = ask(&self.journal, "turn_in_quest", &[text("Errand")]);
                let heard = ask(&self.journal, "hear_event", &[text("Done"), one.clone()]);
                let saved = ask(&self.journal, "save_bytes", &[]);
                self.note(&["paying", &self.errand(), &self.keys()]);
                self.note(&["refused", &again, &heard, &saved, &add()]);
            }
            "Said.Yes" => {
                let running = ask(&self.dialogue, "is_running", &[]);
                let again = ask(&self.dialogue, "start_dialogue", &[text("Agree")]);
                let saved = ask(&self.dialogue, "save_session", &[]);
                self.note(&["acting", &running, &again, &saved, &self.keys()]);
            }
            // A tick lends nothing of the bag or the journal: writes are taken.
            "State.Combat" => {
                let fits = ask(&self.bag, "can_add_item", &[text("Key"), one.clone()]);
                let heard = ask(&self.journal, "hear_event", &[text("Done"), one.clone()]);
                self.note(&["ticking", &fits, &heard, &add()]);
            }
            _ => {}
        }
    }
}

pub(crate) async fn drive(root: &Gd<Node>) -> bool {
    let hero = root.get_node_as::<AbilitySystemComponent>("Hero/AbilitySystemComponent");
    let bag = root.get_node_as::<ItemBag>("Hero/Bag");
    let mut journal = root.get_node_as::<QuestJournal>("Hero/Journal");
    let mut dialogue = root.get_node_as::<DialogueRunner>("Hero/Dialogue");
    let mut runner = root.get_node_as::<StateTreeRunner>("Hero/Runner");
    let reach = Reach {
        bag: bag.clone().upcast(),
        journal: journal.clone().upcast(),
        dialogue: dialogue.clone().upcast(),
        said: Rc::default(),
    };
    let inside = reach.clone();
    hero.signals()
        .tag_added()
        .connect(move |tag| inside.tag_added(&tag.to_string()));
    let inside = reach.clone();
    hero.signals().tag_removed().connect(move |tag| {
        if tag == "Worn.Ring" {
            let rings = ask(&inside.bag, "count_of", &[text("Ring")]);
            inside.note(&["gone", &rings]);
        }
    });
    let inside = reach.clone();
    bag.signals().items_changed().connect(move || {
        let talking = ask(&inside.dialogue, "is_running", &[]);
        inside.note(&["bag", &inside.keys(), &inside.errand(), &talking]);
    });
    let inside = reach.clone();
    journal
        .signals()
        .quest_state_changed()
        .connect(move |quest, state| {
            let talking = ask(&inside.dialogue, "is_running", &[]);
            let asked = ask(&inside.journal, "quest_state", &[quest.to_variant()]);
            inside.note(&["quest", &state.to_string(), &asked, &talking]);
        });

    let ring = reach.bag.clone();
    ask(&ring, "add_item", &[text("Ring"), 1.to_variant()]);
    let mut held = check("a_ring_is_in_the_bag", reach.heard(&["bag 0 1 false"]));
    let at = bag.bind().find_item("Ring".into());
    let slots = PackedStringArray::from(&[GString::from("Finger")][..]);
    let worn = ItemBag::equip_item(bag.clone(), at, slots);
    let told = reach.heard(&["wearing 1 false [] false", "bag 0 1 false"]);
    let after = bag.bind().is_slot_worn("Finger".into()) && bag.bind().count_of("Ring".into()) == 0;
    held &= check(
        "a_listener_calls_the_bag_during_a_wear",
        worn && told && after,
    );

    let accepted = journal.bind_mut().accept_quest("Errand".into());
    let heard = journal.bind_mut().hear_event("Done".into(), 1);
    reach.said.borrow_mut().clear();
    let paid = ask(&reach.journal, "turn_in_quest", &[text("Errand")]) == "true";
    let told = reach.heard(&[
        "paying 2 0",
        "refused false false [] false",
        "quest 3 3 false",
        "bag 1 3 false",
    ]);
    let once = bag.bind().count_of("Key".into()) == 1;
    held &= check(
        "a_listener_calls_the_journal_during_a_payment",
        accepted && heard && paid && told && once,
    );

    let started = dialogue.bind_mut().start_dialogue("Agree".into());
    let told = reach.heard(&["acting true false [] 1", "quest 2 2 true", "bag 2 3 true"]);
    let once = bag.bind().count_of("Key".into()) == 2;
    held &= check(
        "a_listener_calls_back_during_a_dialogue",
        started && told && once,
    );

    let entity = hero.bind().entity();
    let armed = entity.is_some_and(|entity| {
        let added = with_world(|world| {
            let tag = world.table().find("Can.Fight")?;
            world.add_tag(entity, tag);
            Some(())
        });
        matches!(added, Ok(Some(())))
    });
    let started = armed && runner.bind_mut().start();
    runner.bind_mut().post_event("Engage".into());
    tick(&mut runner, 1).await;
    let told = reach.heard(&["bag 3 3 true", "ticking true true true"]);
    held &= check(
        "a_listener_writes_during_a_tick",
        started && told && active(&runner) == "Attack",
    );

    // A node is not freed from inside its own signal: the engine writes to the
    // emitter once each listener returns. The binding refuses, and the node is
    // whole afterwards; `queue_free` is how it leaves.
    let answered = Rc::new(Cell::new(false));
    let (own, held_answer) = (bag.clone(), answered.clone());
    bag.signals().items_changed().connect(move || {
        // A write is still taken from under the signal.
        let node = own.clone().upcast::<Node>();
        held_answer.set(ask(&node, "can_add_item", &[text("Key"), 1.to_variant()]) == "true");
        own.clone().free();
    });
    ask(&reach.bag, "add_item", &[text("Key"), 1.to_variant()]);
    let own = journal.clone();
    journal
        .signals()
        .quest_state_changed()
        .connect(move |_, _| own.clone().free());
    ask(&reach.journal, "accept_quest", &[text("Later")]);
    let own = dialogue.clone();
    dialogue
        .signals()
        .dialogue_ended()
        .connect(move || own.clone().free());
    ask(&reach.dialogue, "continue_dialogue", &[]);
    let whole = [
        bag.is_instance_valid(),
        journal.is_instance_valid(),
        dialogue.is_instance_valid(),
    ];
    held &= check(
        "a_node_is_not_freed_from_its_own_signal",
        whole == [true; 3] && answered.get(),
    );
    reach.said.borrow_mut().clear();

    // What is worn leaves with its bag, and the tag it brought is told then.
    bag.free();
    let told = reach.heard(&["gone 0"]);
    held &= check("a_listener_calls_a_bag_that_is_leaving", told);

    held & leaving::drive(root).await
}
