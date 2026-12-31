//! What a runner says of its tasks, its failures, its events and its records,
//! and that one frame advances it once.

use crate::drive::{frame, junk, listen, refusal, tick};
use crate::{active, check, replaced, twins, written};
use godot::classes::{Engine, Node};
use godot::obj::Singleton;
use godot::prelude::*;
use states_core::{
    Board, Compiled, Duty, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId,
    TreeCode,
};
use states_godot::StateTreeRunner;
use std::cell::Cell;
use std::rc::Rc;

pub(crate) const ROOT: &[StateId] = &[StateId(0)];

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
        &["Nobody"]
    }
    fn task_names(&self) -> &'static [&'static str] {
        &["Try"]
    }
    fn conditions_read(&self) -> Reads {
        Reads::default()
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

/// One state that asks two queries the game does not have: by the time the state
/// is told, both tasks have ended and both answers wait to be said.
struct Asking;

impl TreeCode for Asking {
    fn name(&self) -> &'static str {
        "Asking"
    }
    fn hash(&self) -> u64 {
        1
    }
    fn state_names(&self) -> &'static [&'static str] {
        &["Asking"]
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
        Reads::default()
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
        2
    }
    fn duty(&self, _: StateId, task: u8) -> Option<Duty> {
        let query = ["Nowhere", "Nothing"].get(usize::from(task))?;
        Some(Duty::Query(query, None))
    }
    fn enter(&self, state: StateId, board: &mut Board) {
        board.open_duty(state, 0);
        board.open_duty(state, 1);
    }
    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        for task in [0, 1] {
            let said = board.status(state, task);
            level.required(usize::from(task), || said);
        }
    }
}

static WRITTEN: &[&dyn TreeCode] = &[
    &written::tree_guard::Tree,
    &written::tree_timer::Tree,
    &Doomed(1),
    &Asking,
    &twins::Twins,
    &twins::Drawn,
];
/// The same game after the tree changed.
static CHANGED: &[&dyn TreeCode] = &[&Doomed(2)];

pub(crate) fn install() {
    states_godot::install(WRITTEN, written::QUERIES);
}

pub(crate) async fn drive(root: &Gd<Node>) -> bool {
    let mut held = cancelled(root);
    held &= once_a_frame(root).await;
    held &= every_physics_step(root).await;
    held &= waited(root).await;
    held &= doomed(root).await;
    held &= stopped_by_a_listener(root);
    held &= silenced_by_a_listener(root);
    held &= restarted_by_a_listener(root).await;
    held &= replaced::given_before_a_restore(root).await;
    held &= replaced::gone_run(root).await;
    held &= twins::twins(root);
    held &= twins::replaced_waits(root);
    held & replaced::refused_queries(root)
}

pub(crate) fn runner(root: &Gd<Node>, name: &str) -> Gd<StateTreeRunner> {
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

/// On the physics clock a tree advances once in every physics step, also in
/// those that share a drawn frame.
async fn every_physics_step(root: &Gd<Node>) -> bool {
    let mut watch = runner(root, "Watch");
    watch.set("process_callback", &1.to_variant());
    watch.bind_mut().start();
    let mut engine = Engine::singleton();
    let ticks = engine.get_physics_ticks_per_second();
    engine.set_physics_ticks_per_second(ticks * 4);
    let tree = root.get_tree();
    frame(root).await;
    frame(root).await;
    tree.signals().physics_frame().to_future().await;
    let drawn = engine.get_process_frames();
    let first = watch.bind_mut().tick_tree(0.1);
    let again = watch.bind_mut().tick_tree(0.1);
    tree.signals().physics_frame().to_future().await;
    let next = watch.bind_mut().tick_tree(0.1);
    let shared = engine.get_process_frames() == drawn;
    engine.set_physics_ticks_per_second(ticks);
    watch.bind_mut().stop();
    watch.set("process_callback", &0.to_variant());
    check(
        "a_tree_on_the_physics_clock_advances_every_physics_step",
        shared && first && !again && next,
    )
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
    let again = doomed.bind_mut().start();
    held &= check(
        "a_finished_tree_starts_again_with_no_stop",
        again && active(&doomed) == "Doomed",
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

/// What was collected for a run is not said once a listener has stopped it.
fn stopped_by_a_listener(root: &Gd<Node>) -> bool {
    let mut doomed = runner(root, "Doomed");
    doomed.bind_mut().stop();
    let started = listen(&mut doomed, "task_started");
    let mut inside = doomed.clone();
    let stop = Callable::from_fn("stop", move |_| inside.bind_mut().stop());
    doomed.connect("state_changed", &stop);
    let began = doomed.bind_mut().start();
    let mut held = check(
        "a_stopped_run_starts_no_task",
        began && started.borrow().is_empty(),
    );
    doomed.disconnect("state_changed", &stop);
    // Stopped and started again from the listener: the new run is told once.
    let done = Rc::new(Cell::new(false));
    let (once, mut inside) = (Rc::clone(&done), doomed.clone());
    let again = Callable::from_fn("again", move |_| {
        if !once.replace(true) {
            inside.bind_mut().stop();
            inside.bind_mut().start();
        }
    });
    doomed.connect("state_changed", &again);
    doomed.bind_mut().start();
    held &= check(
        "a_run_started_again_is_told_once",
        *started.borrow() == ["Try"],
    );
    doomed.disconnect("state_changed", &again);
    doomed.bind_mut().stop();
    held
}

/// Neither a task's end nor a query's answer is said once a listener has
/// stopped or replaced the run it came from.
fn silenced_by_a_listener(root: &Gd<Node>) -> bool {
    let mut asking = runner(root, "Asking");
    let ended = listen(&mut asking, "task_ended");
    let answered = listen(&mut asking, "query_answered");
    let said = || (ended.borrow().len(), answered.borrow().len());
    let began = asking.bind_mut().start();
    let mut held = check("both_are_said_when_nobody_stops", began && said() == (2, 2));
    let saved = asking.bind().save_state();
    held &= check("an_asking_run_is_saved", !saved.is_empty());
    let mut inside = asking.clone();
    let stop = Callable::from_fn("stop", move |_| inside.bind_mut().stop());
    let mut inside = asking.clone();
    let restore = Callable::from_fn("restore", move |_| {
        inside.bind_mut().restore_state(saved.clone());
    });
    // The listener, the signal it acts from, and what was said by then.
    for (name, signal, act, expected) in [
        ("a_stop_says_nothing_more", "state_changed", &stop, (0, 0)),
        (
            "a_restore_says_nothing_of_the_run_it_replaced",
            "state_changed",
            &restore,
            (0, 0),
        ),
        ("a_stop_at_a_task_end_is_final", "task_ended", &stop, (1, 0)),
        (
            "a_restore_at_a_task_end_is_final",
            "task_ended",
            &restore,
            (1, 0),
        ),
        (
            "a_stop_at_an_answer_is_final",
            "query_answered",
            &stop,
            (2, 1),
        ),
        (
            "a_restore_at_an_answer_is_final",
            "query_answered",
            &restore,
            (2, 1),
        ),
    ] {
        asking.bind_mut().stop();
        ended.borrow_mut().clear();
        answered.borrow_mut().clear();
        asking.connect(signal, act);
        asking.bind_mut().start();
        asking.disconnect(signal, act);
        held &= check(name, said() == expected);
    }
    asking.bind_mut().stop();
    held
}

/// A listener that starts the tree again as it ends keeps what it posts.
async fn restarted_by_a_listener(root: &Gd<Node>) -> bool {
    let mut doomed = runner(root, "Doomed");
    doomed.bind_mut().start();
    let cancelled = listen(&mut doomed, "event_cancelled");
    let unhandled = listen(&mut doomed, "event_unhandled");
    let mut inside = doomed.clone();
    let again = Callable::from_fn("again", move |_| {
        inside.bind_mut().stop();
        inside.bind_mut().start();
        inside.bind_mut().post_event("Nobody".into());
    });
    doomed.connect("event_unhandled", &again);
    doomed.bind_mut().complete_task("Try".into(), false);
    tick(&mut doomed, 1).await;
    doomed.bind_mut().post_event("Nobody".into());
    tick(&mut doomed, 1).await;
    doomed.disconnect("event_unhandled", &again);
    let held = check(
        "an_event_posted_to_the_next_run_is_kept",
        unhandled.borrow().len() == 1 && cancelled.borrow().is_empty(),
    );
    doomed.bind_mut().stop();
    held
}
