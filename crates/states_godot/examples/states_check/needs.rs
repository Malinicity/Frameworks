//! A runner whose tree reads what the runner has no node for refuses to start,
//! and one that has them starts. A node freed under a running tree stops its
//! ticks until another is in its place.

use crate::active;
use crate::check;
use crate::drive::{Heard, frame, listen, refusal};
use godot::classes::Node;
use godot::prelude::*;
use rpg_godot::{DialogueRunner, ItemBag, QuestJournal};
use states_core::{
    Board, Compiled, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, TreeCode,
};
use states_godot::StateTreeRunner;

const ROOT: &[StateId] = &[StateId(0)];

/// One state with nothing to do, of a tree whose conditions ask what it says.
pub(super) struct Gated {
    name: &'static str,
    reads: Reads,
}

pub(super) const QUESTING: Gated = Gated {
    name: "Gated",
    reads: Reads {
        items: false,
        quests: true,
    },
};

pub(super) const COUNTING: Gated = Gated {
    name: "Counting",
    reads: Reads {
        items: true,
        quests: false,
    },
};

impl TreeCode for Gated {
    fn name(&self) -> &'static str {
        self.name
    }
    fn hash(&self) -> u64 {
        1
    }
    fn state_names(&self) -> &'static [&'static str] {
        &["Gated"]
    }
    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn event_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn conditions_read(&self) -> Reads {
        self.reads
    }
    fn held(&self, _: StateId) -> &'static [u16] {
        &[]
    }
    fn path(&self, leaf: StateId) -> Option<&'static [StateId]> {
        (leaf.0 == 0).then_some(ROOT)
    }
    fn start(&self, select: &mut Selection<'_, Compiled>, _: &Facts<'_>) -> Option<Move<StateId>> {
        select.go(ROOT, 0)
    }
    fn transition(
        &self,
        _: Priority,
        _: &mut Selection<'_, Compiled>,
        _: &Facts<'_>,
    ) -> Option<Move<StateId>> {
        None
    }
    fn tasks(&self, _: StateId) -> usize {
        0
    }
    fn enter(&self, _: StateId, _: &mut Board) {}
    fn tick(&self, _: StateId, _: &mut Level<'_, Failed>, _: &mut Board) {}
}

fn point(runner: &mut Gd<StateTreeRunner>, property: &str, path: &str) {
    runner.set(property, &NodePath::from(path).to_variant());
}

/// Whether a start is refused and leaves nothing behind.
fn refused(runner: &mut Gd<StateTreeRunner>, dialogue: &Gd<DialogueRunner>, told: &Heard) -> bool {
    let started = runner.bind_mut().start();
    let still = !runner.bind().is_running() && active(runner).is_empty();
    !started && still && !dialogue.bind().is_running() && told.borrow().is_empty()
}

/// Put a node named `Spare` beside the runner.
fn spare(runner: &Gd<StateTreeRunner>, mut node: Gd<Node>) -> Option<Gd<Node>> {
    node.set_name("Spare");
    runner.get_parent()?.add_child(&node);
    Some(node)
}

/// Whether the tree of `name`, its node at `property` freed while it runs, is
/// left as it was and not ticked until there is one there again.
fn starved(
    runner: &mut Gd<StateTreeRunner>,
    (name, property): (&str, &str),
    make: fn() -> Gd<Node>,
) -> Option<bool> {
    runner.set("tree_name", &name.to_variant());
    let first = spare(runner, make())?;
    point(runner, property, "../Spare");
    let started = runner.bind_mut().start();
    let before = active(runner);
    first.free();
    let ticked = runner.bind_mut().tick_tree(0.1);
    let again = runner.bind_mut().tick_tree(0.1);
    let kept = runner.bind().is_running() && active(runner) == before;
    let second = spare(runner, make())?;
    let resumed = runner.bind_mut().tick_tree(0.1);
    runner.bind_mut().stop();
    second.free();
    Some(started && !ticked && !again && kept && resumed)
}

/// The runner is left as it was found: stopped, with all its nodes.
pub(super) async fn drive(runner: &mut Gd<StateTreeRunner>, dialogue: &Gd<DialogueRunner>) -> bool {
    let told = listen(runner, "state_changed");
    point(runner, "bag", "");
    let mut held = check(
        "a_tree_that_counts_items_needs_a_bag",
        refused(runner, dialogue, &told),
    );
    point(runner, "bag", "../Journal");
    held &= check(
        "a_node_that_is_no_bag_is_none",
        refused(runner, dialogue, &told),
    );
    point(runner, "bag", "../Bag");

    runner.set("tree_name", &"Gated".to_variant());
    point(runner, "journal", "");
    held &= check(
        "a_tree_that_asks_about_quests_needs_a_journal",
        refused(runner, dialogue, &told),
    );
    point(runner, "journal", "../Journal");
    let started = runner.bind_mut().start();
    let saved = runner.bind().save_state();
    runner.bind_mut().stop();
    held &= check("with_its_journal_it_starts", started && !saved.is_empty());
    point(runner, "journal", "");
    let restored = runner.bind_mut().restore_state(saved.clone());
    held &= check(
        "a_restore_needs_the_journal_too",
        !restored && refusal(runner) == "refused" && !runner.bind().is_running(),
    );
    point(runner, "journal", "../Journal");
    // It reads no item, so it asks for no bag.
    point(runner, "bag", "");
    let restored = runner.bind_mut().restore_state(saved);
    held &= check("and_needs_no_bag", restored);
    runner.bind_mut().stop();
    point(runner, "bag", "../Bag");

    let journal = || QuestJournal::new_alloc().upcast::<Node>();
    held &= check(
        "a_journal_freed_under_a_tree_stops_its_ticks",
        starved(runner, ("Gated", "journal"), journal) == Some(true),
    );
    point(runner, "journal", "../Journal");
    // The tick that resumed took this frame. The first signal can still be
    // of this one.
    let node = runner.clone().upcast::<Node>();
    frame(&node).await;
    frame(&node).await;
    let bag = || ItemBag::new_alloc().upcast::<Node>();
    held &= check(
        "a_bag_freed_under_a_tree_stops_its_ticks",
        starved(runner, ("Counting", "bag"), bag) == Some(true),
    );
    point(runner, "bag", "../Bag");
    runner.set("tree_name", &"Stall".to_variant());
    held
}
