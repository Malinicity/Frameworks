//! What a runner says of its tasks, its failures, its events and its records,
//! and that one frame advances it once.

use crate::drive::{frame, junk, listen, refusal, tick};
use crate::{active, check, written};
use godot::classes::Node;
use godot::prelude::*;
use states_core::{
    Board, Compiled, Facts, Failed, Level, Move, Priority, Selection, StateId, TreeCode,
};
use states_godot::StateTreeRunner;

const ROOT: &[StateId] = &[StateId(0)];

/// One state with one game task and nowhere to go when it fails.
struct Doomed(u64);

impl TreeCode for Doomed {
    fn name(&self) -> &'static str {
        "Doomed"
    }
    fn hash(&self) -> u64 {
        self.0
    }
    fn state_names(&self) -> &'static [&'static str] {
        &["Doomed"]
    }
    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn event_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn task_names(&self) -> &'static [&'static str] {
        &["Try"]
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
        1
    }
    fn enter(&self, state: StateId, board: &mut Board) {
        board.open(state, 0, 0);
    }
    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        let said = board.status(state, 0);
        level.required(0, || said);
    }
}

static WRITTEN: &[&dyn TreeCode] = &[
    &written::tree_guard::Tree,
    &written::tree_timer::Tree,
    &Doomed(1),
];
/// The same game after the tree changed.
static CHANGED: &[&dyn TreeCode] = &[&Doomed(2)];

pub(crate) fn install() {
    states_godot::install(WRITTEN, written::QUERIES);
}

pub(crate) async fn drive(root: &Gd<Node>) -> bool {
    let mut held = cancelled(root);
    held &= once_a_frame(root).await;
    held &= waited(root).await;
    held & doomed(root).await
}

fn runner(root: &Gd<Node>, name: &str) -> Gd<StateTreeRunner> {
    root.get_node_as::<StateTreeRunner>(&["Hero/", name].concat())
}

fn cancelled(root: &Gd<Node>) -> bool {
    let mut guard = runner(root, "Runner");
    guard.bind_mut().stop();
    let heard = listen(&mut guard, "event_cancelled");
    guard.bind_mut().start();
    guard.bind_mut().post_event("Die".into());
    guard.bind_mut().stop();
    check(
        "an_event_left_at_a_stop_is_told_cancelled",
        *heard.borrow() == ["Die"],
    )
}

async fn once_a_frame(root: &Gd<Node>) -> bool {
    let mut guard = runner(root, "Runner");
    guard.bind_mut().start();
    frame(root).await;
    let first = guard.bind_mut().tick_tree(0.1);
    let second = guard.bind_mut().tick_tree(0.1);
    frame(root).await;
    let next = guard.bind_mut().tick_tree(0.1);
    guard.bind_mut().stop();
    check("one_frame_advances_a_tree_once", first && !second && next)
}

/// A task the tree does itself by waiting.
async fn waited(root: &Gd<Node>) -> bool {
    let mut timer = runner(root, "Timer");
    let ended = listen(&mut timer, "task_ended");
    let started = timer.bind_mut().start();
    frame(root).await;
    timer.bind_mut().tick_tree(1.5);
    let said = *ended.borrow() == ["Waiting true"];
    check("a_wait_that_ends_is_heard", started && said)
}

async fn doomed(root: &Gd<Node>) -> bool {
    let mut doomed = runner(root, "Doomed");
    let ended = listen(&mut doomed, "task_ended");
    let failed = listen(&mut doomed, "failed");
    let finished = listen(&mut doomed, "finished");
    let started = doomed.bind_mut().start();
    let saved = doomed.bind().save_state();
    let mut held = check(
        "a_save_says_nothing_was_refused",
        started && !saved.is_empty() && refusal(&doomed).is_empty(),
    );
    doomed.bind_mut().complete_task("Try".into(), false);
    tick(&mut doomed, 2).await;
    held &= check(
        "a_game_task_that_fails_is_heard_once",
        *ended.borrow() == ["Doomed false"],
    );
    held &= check(
        "a_root_failure_says_its_cause",
        *failed.borrow() == ["Doomed 0"] && *finished.borrow() == ["false"],
    );
    doomed.bind_mut().stop();
    states_godot::install(CHANGED, written::QUERIES);
    let restored = doomed.bind_mut().restore_state(saved.clone());
    held &= check(
        "a_changed_tree_is_incompatible",
        !restored && refusal(&doomed) == "incompatible",
    );
    install();
    let restored = doomed.bind_mut().restore_state(junk());
    held &= check(
        "a_damaged_record_is_refused",
        !restored && refusal(&doomed) == "refused",
    );
    let restored = doomed.bind_mut().restore_state(saved);
    let landed = restored && active(&doomed) == "Doomed";
    held & check(
        "a_restore_clears_the_refusal",
        landed && refusal(&doomed).is_empty(),
    )
}
