//! The second run: the other cores installed, a tree that talks through the
//! dialogue runner, pays into the bag and starts a quest.

mod written {
    #![allow(dead_code)]
    include!("stall.rs");
}

mod gossip;
mod talks;

use crate::drive::tick;
use crate::needs;
use crate::{active, check};
use dialogue_core::bridge::Keys;
use dialogue_core::{Action, StateId};
use gas_core::library::Library;
use gas_core::world::World;
use godot::prelude::*;
use inventory_core::equipment::Kits;
use inventory_core::{
    CatalogBuilder, ItemProtoId, ItemPrototype, Mass, Rules, SlotSet, StateSchema,
};
use quest_core::reward::Rewards;
use quest_core::{Abandon, BookBuilder, EventKey, Goal, Mode, ObjectiveDef, QuestDef, QuestId};
use rpg_godot::{Content, DialogueRunner, ItemBag, QuestJournal, Talk};
use states_core::TreeCode;
use states_godot::StateTreeRunner;
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) fn content() -> Option<Content> {
    let mut items = CatalogBuilder::new();
    let key = ItemPrototype {
        size: (1, 1),
        mass: Mass(1),
        max_stack: 10,
        slots: SlotSet::default(),
        fills: 1,
        state: StateSchema::new(&[])?,
    };
    items.add(key).ok()?;
    let mut quests = BookBuilder::default();
    let errand = QuestDef {
        requires: Vec::new(),
        objectives: vec![ObjectiveDef {
            goal: Goal::Event(EventKey(0)),
            target: 1,
            optional: false,
            hidden: false,
        }],
        mode: Mode::All,
        fail_when: Vec::new(),
        time_limit: None,
        abandon: Abandon::Forbidden,
        repeat_after: None,
        reward: None,
    };
    quests.add(errand).ok()?;
    Some(Content {
        catalog: Rc::new(items.build()),
        rules: Rules {
            grid: None,
            capacity: None,
            max_items: 8,
        },
        items: vec![("Key", ItemProtoId(0))],
        slots: Vec::new(),
        kits: Kits::default(),
        book: Rc::new(quests.build().ok()?),
        quests: vec![("Errand", QuestId(0))],
        events: Vec::new(),
        levels: Vec::new(),
        rewards: Rewards::default(),
        item_levels: Vec::new(),
        attribute_levels: Vec::new(),
        tag_levels: Vec::new(),
        scripts: Box::new(gossip::Both),
        talks: vec![
            Talk {
                name: "Gossip",
                id: gossip::GOSSIP,
                entry: StateId(0),
            },
            Talk {
                name: "Smith",
                id: written::SMITH,
                entry: StateId(0),
            },
        ],
        memory_vars: 0,
        memory_shape: vec![
            (written::SMITH, written::SMITH_STATES),
            (gossip::GOSSIP, gossip::GOSSIP_STATES),
        ],
        // A conversation is saved only by content that names its schema.
        memory_schema: 1,
        keys: Keys::default(),
    })
}

/// The written tree and one that asks about a quest.
static TREES: &[&dyn TreeCode] = &[
    &written::tree_stall::Tree,
    &needs::QUESTING,
    &needs::COUNTING,
];

/// The world, the content of the cores and the trees.
pub(crate) fn install(world: World) -> Option<()> {
    rpg_godot::install_game(world, Library::default(), content()?).ok()?;
    states_godot::install(TREES, written::QUERIES);
    Some(())
}

/// Whether an action on a journal that was freed is refused.
fn gone_journal(check_node: &Gd<Node>) -> bool {
    let hero = check_node.get_node_as::<Node>("Hero");
    let component = gas_godot::find_for_node(&hero);
    let owner = component.and_then(|component| component.bind().entity());
    owner.is_some_and(|owner| {
        let mut gone = QuestJournal::new_alloc();
        gone.clone().free();
        !rpg_godot::perform(owner, None, Some(&mut gone), Action::StartQuest(0))
    })
}

pub(crate) async fn drive(check_node: &Gd<Node>) -> bool {
    let mut runner = check_node.get_node_as::<StateTreeRunner>("Hero/Runner");
    let mut dialogue = check_node.get_node_as::<DialogueRunner>("Hero/Dialogue");
    let bag = check_node.get_node_as::<ItemBag>("Hero/Bag");
    let journal = check_node.get_node_as::<QuestJournal>("Hero/Journal");
    let ended = Rc::new(RefCell::new(Vec::new()));
    let heard = Rc::clone(&ended);
    runner
        .signals()
        .task_ended()
        .connect(move |state, ok| heard.borrow_mut().push((state.to_string(), ok)));
    let needed = needs::drive(&mut runner, &dialogue).await;
    let started = runner.bind_mut().start();
    let talking = dialogue.bind().is_running();
    let mut held = needed & check("a_state_starts_its_dialogue", started && talking);
    tick(&mut runner, 2).await;
    held &= check(
        "the_tree_waits_for_the_dialogue",
        active(&runner) == "Greet",
    );
    dialogue.bind_mut().continue_dialogue();
    let early = runner.bind().save_state();
    let busy = early.is_empty() && runner.bind().record_refusal() == "busy";
    held &= check("an_ending_not_yet_taken_is_not_saved", busy);
    tick(&mut runner, 2).await;
    held &= check("the_end_of_the_talk_moves_on", active(&runner) == "Pay");
    let paid = bag.bind().units_of(0) == 2;
    held &= check("a_state_pays_into_the_bag", paid);
    let accepted = journal.bind().quest_state(StringName::from("Errand")) == 2;
    held &= check("a_state_starts_a_quest", accepted);
    held &= check(
        "a_journal_that_is_gone_is_no_journal",
        gone_journal(check_node),
    );
    let told = ended.borrow().clone();
    let paid = told.contains(&(String::from("Pay"), true));
    held &= check("the_tasks_a_state_did_are_heard", paid);
    let path = runner.bind().active_path();
    let path = path.as_slice().iter().map(ToString::to_string);
    let whole = path.collect::<Vec<_>>() == ["Stall", "Pay"];
    held &= check("the_active_path_is_read_root_first", whole);
    let failed = told.contains(&(String::from("Pay"), false));
    held &= check("an_optional_task_may_fail", failed);
    let counted = runner.bind().number_variable("keys".into()) == 2.0;
    held &= check("a_value_of_the_game_is_read", counted);
    let written = runner.bind_mut().set_number_variable("keys".into(), 5.0);
    held &= check("and_is_never_written", !written);
    tick(&mut runner, 2).await;
    held &= check("what_was_done_counts_as_success", active(&runner) == "Shut");
    let shut = runner.bind().save_state();
    runner.bind_mut().post_event("Again".into());
    tick(&mut runner, 1).await;
    let again = active(&runner) == "Greet" && dialogue.bind().is_running();
    held &= check("the_state_talks_again", again);
    let saved = runner.bind().save_state();
    runner.bind_mut().stop();
    let silent = !dialogue.bind().is_running();
    held &= check("leaving_a_state_ends_its_dialogue", silent);
    // Restored without its dialogue, the task cannot be waited for.
    let restored = runner.bind_mut().restore_state(saved);
    tick(&mut runner, 3).await;
    let gave_up = restored && active(&runner) == "Shut";
    held &= check("a_lost_dialogue_fails_the_task", gave_up);
    runner.bind_mut().post_event("Again".into());
    tick(&mut runner, 1).await;
    held & talks::rebind(&mut runner, &mut dialogue, shut).await
}
