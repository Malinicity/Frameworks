//! What the signals of the cores' nodes ask of the Rust allocator. Each scenario runs the
//! same warmed calls twice, with nobody connected and with a receiver of every signal: the
//! difference is what emitting asks, which is the one block of the engine binding for each
//! emission heard. With nobody connected an emission builds nothing.

use crate::cost;
use crate::drive::frame;
use crate::{check, reports};
use dialogue_core::run::Cx;
use dialogue_core::{
    DialogueId, Input, Library, Prompt, Script, Segment, SpeakerId, StateId, Step,
};
use gas_core::library::Library as Definitions;
use gas_core::world::World;
use godot::classes::{InputEvent, InputEventKey, Node, SubViewport};
use godot::global::Key;
use godot::prelude::*;
use inventory_core::equipment::Kits;
use inventory_core::{
    CatalogBuilder, Grid, ItemProtoId, ItemPrototype, Mass, Rules, SlotSet, StateSchema,
};
use quest_core::reward::Rewards;
use quest_core::{Abandon, BookBuilder, EventKey, Goal, Mode, ObjectiveDef, QuestDef, QuestId};
use rpg_godot::{Content, DialogueRunner, ItemBag, ItemGrid, QuestJournal, Talk};
use states_godot::StateTreeRunner;
use std::cell::Cell;
use std::rc::Rc;

const WARMUP: usize = 8;
const MEASURED: usize = 32;

const CHAT: DialogueId = DialogueId(0);
static LINE: [Segment; 1] = [Segment::Plain("Have you heard?")];

/// One line, one wait, and it ends.
struct Chat;

impl Script for Chat {
    fn hash(&self) -> u64 {
        9
    }

    fn advance(&self, cx: &mut Cx<'_>, _input: Input) -> Step {
        match cx.session.state().0 {
            0 => {
                cx.session.goto(StateId(1));
                cx.presenting(StateId(0));
                Step::Prompt(Prompt::Line {
                    speaker: SpeakerId(1),
                    portrait: 0,
                    text: &LINE,
                    voice: None,
                })
            }
            1 => {
                cx.session.goto(StateId(2));
                cx.presenting(StateId(1));
                Step::Prompt(Prompt::Wait(1.0))
            }
            _ => Step::End,
        }
    }

    fn restore_prompt(&self, _: StateId, _: StateId, _: (u16, u16)) -> Option<Prompt> {
        None
    }
}

impl Library for Chat {
    fn script(&self, id: DialogueId) -> Option<&dyn Script> {
        (id == CHAT).then_some(self as &dyn Script)
    }
}

fn content() -> Option<Content> {
    let mut items = CatalogBuilder::new();
    let key = ItemPrototype {
        size: (1, 1),
        mass: Mass(1),
        max_stack: 10,
        slots: SlotSet::default(),
        fills: 0,
        state: StateSchema::new(&[])?,
    };
    items.add(key).ok()?;
    let mut quests = BookBuilder::default();
    let errand = QuestDef {
        requires: Vec::new(),
        objectives: vec![ObjectiveDef {
            goal: Goal::Event(EventKey(0)),
            target: 2,
            optional: false,
            hidden: false,
        }],
        mode: Mode::All,
        fail_when: Vec::new(),
        time_limit: None,
        abandon: Abandon::Reset,
        repeat_after: None,
        reward: None,
    };
    quests.add(errand).ok()?;
    Some(Content {
        catalog: Rc::new(items.build()),
        rules: Rules {
            grid: Some(Grid {
                width: 2,
                height: 1,
                may_turn: false,
            }),
            capacity: None,
            max_items: 2,
        },
        items: vec![("Key", ItemProtoId(0))],
        slots: Vec::new(),
        kits: Kits::default(),
        book: Rc::new(quests.build().ok()?),
        quests: vec![("Errand", QuestId(0))],
        events: vec![("Found", EventKey(0))],
        levels: Vec::new(),
        rewards: Rewards::default(),
        item_levels: Vec::new(),
        attribute_levels: Vec::new(),
        tag_levels: Vec::new(),
        scripts: Box::new(Chat),
        talks: vec![Talk {
            name: "Chat",
            id: CHAT,
            entry: StateId(0),
        }],
        memory_vars: 0,
        memory_shape: vec![(CHAT, 3)],
        memory_schema: 1,
        keys: dialogue_core::bridge::Keys::default(),
    })
}

/// The written trees, and the content of the cores.
pub(crate) fn install(world: World, library: Definitions) -> Option<()> {
    rpg_godot::install_game(world, library, content()?).ok()?;
    reports::install();
    Some(())
}

/// How many emissions the receivers heard.
#[derive(Clone, Default)]
struct Heard(Rc<Cell<u64>>);

/// Receivers of `signals` of `node`, taken off when dropped.
struct Listening {
    node: Gd<Node>,
    connected: Vec<(StringName, Callable)>,
}

impl Listening {
    fn to<T: Inherits<Node>>(node: &Gd<T>, signals: &[&str], heard: &Heard) -> Self {
        let mut node = node.clone().upcast::<Node>();
        let connected = signals
            .iter()
            .map(|signal| {
                let count = Rc::clone(&heard.0);
                let receiver = Callable::from_fn("counted", move |_| count.set(count.get() + 1));
                let signal = StringName::from(*signal);
                node.connect(&signal, &receiver);
                (signal, receiver)
            })
            .collect();
        Self { node, connected }
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        for (signal, receiver) in &self.connected {
            self.node.disconnect(signal, receiver);
        }
    }
}

/// The blocks asked for by `work`, run its measured times after its warmup times.
fn made(mut work: impl FnMut()) -> u64 {
    for _ in 0..WARMUP {
        work();
    }
    let before = cost::asked();
    for _ in 0..MEASURED {
        work();
    }
    cost::asked() - before
}

/// Says what a scenario came to and holds it to its account: what connecting added is one
/// block for each emission heard while counting, and `text` besides.
fn account(name: &str, quiet: u64, loud: u64, heard: u64, text: u64) -> bool {
    let parts = [quiet, loud, heard, text].map(|part| part.to_string());
    let line = ["cost ", name, " quiet ", &parts[0], " loud ", &parts[1]].concat();
    let line = [&line, " heard ", &parts[2], " text ", &parts[3]].concat();
    godot::global::print(&[GString::from(&line).to_variant()]);
    let heard_something = heard > 0;
    let added = loud.checked_sub(quiet) == Some(heard + text);
    check(&["said_", name].concat(), heard_something && added)
}

/// Runs `work` with nobody connected and then with receivers of `signals`.
fn compare<T: Inherits<Node>>(
    name: &str,
    node: &Gd<T>,
    signals: &[&str],
    mut work: impl FnMut(),
) -> (u64, u64, u64) {
    let quiet = made(&mut work);
    let heard = Heard::default();
    let listening = Listening::to(node, signals, &heard);
    for _ in 0..WARMUP {
        work();
    }
    let before = (cost::asked(), heard.0.get());
    for _ in 0..MEASURED {
        work();
    }
    let (loud, told) = (cost::asked() - before.0, heard.0.get() - before.1);
    drop(listening);
    godot::global::print(&[["measured ", name].concat().to_variant()]);
    (quiet, loud, told)
}

fn bag_and_grid(root: &Gd<Node>) -> bool {
    let bag = root.get_node_as::<ItemBag>("Hero/Bag");
    let key = StringName::from("Key");
    let (quiet, loud, heard) = compare("bag", &bag, &["items_changed"], || {
        ItemBag::add_item(bag.clone(), key.clone(), 1);
        ItemBag::remove_item(bag.clone(), 0);
    });
    let mut held = account("items_changed", quiet, loud, heard, 0);

    let mut screen = SubViewport::new_alloc();
    root.clone().add_child(&screen);
    let mut grid = ItemGrid::new_alloc();
    screen.add_child(&grid);
    grid.bind_mut().set_bag(Some(bag.clone()));
    ItemBag::add_item(bag.clone(), key, 1);
    grid.grab_focus();
    let events = [Key::ENTER, Key::RIGHT, Key::LEFT].map(|key| {
        let mut event = InputEventKey::new_gd();
        event.set_keycode(key);
        event.set_physical_keycode(key);
        event.set_pressed(true);
        event.upcast::<InputEvent>()
    });
    let signals = ["item_activated", "item_focused"];
    let (quiet, loud, heard) = compare("grid", &grid, &signals, || {
        for event in &events {
            screen.push_input(event);
        }
    });
    held &= account("grid_items", quiet, loud, heard, 0);
    screen.free();
    ItemBag::remove_item(bag, 0);
    held
}

fn journal(root: &Gd<Node>) -> bool {
    let mut journal = root.get_node_as::<QuestJournal>("Hero/Journal");
    let (quest, event) = (StringName::from("Errand"), StringName::from("Found"));
    let signals = [
        "quest_state_changed",
        "objective_progressed",
        "objective_completed",
        "quest_ready",
    ];
    let (quiet, loud, heard) = compare("journal", &journal.clone(), &signals, || {
        let mut held = journal.bind_mut();
        held.accept_quest(quest.clone());
        held.hear_event(event.clone(), 1);
        held.hear_event(event.clone(), 1);
        held.abandon_quest(quest.clone());
    });
    account("quests", quiet, loud, heard, 0)
}

fn dialogue(root: &Gd<Node>) -> bool {
    let mut runner = root.get_node_as::<DialogueRunner>("Hero/Dialogue");
    let name = StringName::from("Chat");
    let signals = ["line_shown", "wait_started", "dialogue_ended"];
    let (quiet, loud, heard) = compare("dialogue", &runner.clone(), &signals, || {
        let mut held = runner.bind_mut();
        held.start_dialogue(name.clone());
        held.continue_dialogue();
        held.continue_dialogue();
    });
    // The words of a line are made for its receivers only; reading them asks the same.
    runner.bind_mut().start_dialogue(name);
    let words = made(|| drop(runner.bind().current_line()));
    runner.bind_mut().cancel_dialogue();
    // One line in each round, and `made` read it as many times.
    let text = words;
    account("dialogue", quiet, loud, heard, text)
}

/// One round of the tree: it starts, takes an event, is answered and stops. Only the calls
/// are counted, each tick in a frame of its own.
async fn round(runner: &mut Gd<StateTreeRunner>, sum: &mut u64) {
    let node = runner.clone().upcast::<Node>();
    let engage = GString::from("Engage");
    let die = GString::from("Die");
    let swing = GString::from("Swing");
    let mut count = |work: &mut dyn FnMut()| {
        let before = cost::asked();
        work();
        *sum += cost::asked() - before;
    };
    count(&mut || {
        runner.bind_mut().start();
        runner.bind_mut().post_event(engage.clone());
    });
    frame(&node).await;
    count(&mut || {
        runner.bind_mut().tick_tree(0.1);
        // No rule of the leaf takes it again.
        runner.bind_mut().post_event(engage.clone());
    });
    frame(&node).await;
    count(&mut || {
        runner.bind_mut().tick_tree(0.1);
        runner.bind_mut().complete_task(swing.clone(), true);
    });
    frame(&node).await;
    count(&mut || {
        runner.bind_mut().tick_tree(0.1);
        runner.bind_mut().post_event(die.clone());
        // Stopped with the event unexamined.
        runner.bind_mut().stop();
    });
}

async fn tree(root: &Gd<Node>) -> bool {
    let mut runner = root.get_node_as::<StateTreeRunner>("Hero/Runner");
    let signals = [
        "state_changed",
        "task_started",
        "task_ended",
        "event_unhandled",
        "event_cancelled",
    ];
    let heard = Heard::default();
    let mut counted = [(0_u64, 0_u64); 2];
    for (loud, slot) in counted.iter_mut().enumerate() {
        let listening = (loud == 1).then(|| Listening::to(&runner, &signals, &heard));
        let mut ignored = 0;
        for _ in 0..WARMUP {
            round(&mut runner, &mut ignored).await;
        }
        let before = heard.0.get();
        for _ in 0..MEASURED {
            round(&mut runner, &mut slot.0).await;
        }
        slot.1 = heard.0.get() - before;
        drop(listening);
    }
    let [(quiet, _), (loud, told)] = counted;
    account("states", quiet, loud, told, 0)
}

pub(crate) async fn drive(root: &Gd<Node>) -> bool {
    let mut held = bag_and_grid(root);
    held &= journal(root);
    held &= dialogue(root);
    held & tree(root).await
}
