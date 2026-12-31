//! Two tasks of one name that wait together: each is told its own numbers and
//! answered by itself.

use super::check;
use super::reports::ROOT;
use gas_godot::AbilitySystemComponent;
use godot::prelude::*;
use states_core::{
    Board, Compiled, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId,
    TreeCode,
};
use states_godot::StateTreeRunner;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub(crate) struct Twins;

impl TreeCode for Twins {
    fn name(&self) -> &'static str {
        "Twins"
    }
    fn hash(&self) -> u64 {
        1
    }
    fn state_names(&self) -> &'static [&'static str] {
        &["Twins"]
    }
    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn event_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn task_names(&self) -> &'static [&'static str] {
        &["Face"]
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
    fn task_numbers(&self, _: StateId, task: u8) -> &'static [f64] {
        if task == 0 { &[1.0] } else { &[2.0] }
    }
    fn enter(&self, state: StateId, board: &mut Board) {
        board.open(state, 0, 0);
        board.open(state, 1, 0);
    }
    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        for task in [0, 1] {
            let said = board.status(state, task);
            level.required(usize::from(task), || said);
        }
    }
}

const CALM: &[StateId] = &[StateId(0), StateId(1)];
const FIGHTING: &[StateId] = &[StateId(0), StateId(2)];

/// Two states that each wait for "Face"; the second holds the tag of a combat.
pub(crate) struct Drawn;

impl TreeCode for Drawn {
    fn name(&self) -> &'static str {
        "Drawn"
    }
    fn hash(&self) -> u64 {
        1
    }
    fn state_names(&self) -> &'static [&'static str] {
        &["Drawn", "Calm", "Fighting"]
    }
    fn tag_names(&self) -> &'static [&'static str] {
        &["State.Combat"]
    }
    fn event_names(&self) -> &'static [&'static str] {
        &["Fight"]
    }
    fn task_names(&self) -> &'static [&'static str] {
        &["Face"]
    }
    fn conditions_read(&self) -> Reads {
        Reads::default()
    }
    fn held(&self, state: StateId) -> &'static [u16] {
        if state.0 == 2 { &[0] } else { &[] }
    }
    fn path(&self, leaf: StateId) -> Option<&'static [StateId]> {
        match leaf.0 {
            1 => Some(CALM),
            2 => Some(FIGHTING),
            _ => None,
        }
    }
    fn start(&self, select: &mut Selection<'_, Compiled>, _: &Facts<'_>) -> Option<Move<StateId>> {
        select.go(CALM, 0)
    }
    fn transition(
        &self,
        priority: Priority,
        select: &mut Selection<'_, Compiled>,
        _: &Facts<'_>,
    ) -> Option<Move<StateId>> {
        let asked = select.leaf()?.0 == 1 && priority == Priority::Normal;
        if asked && select.event() == Some(EventId(0)) {
            return select.go(FIGHTING, 1).map(Move::by_event);
        }
        None
    }
    fn tasks(&self, state: StateId) -> usize {
        usize::from(state.0 > 0)
    }
    fn task_numbers(&self, state: StateId, _: u8) -> &'static [f64] {
        if state.0 == 1 { &[1.0] } else { &[2.0] }
    }
    fn enter(&self, state: StateId, board: &mut Board) {
        if state.0 > 0 {
            board.open(state, 0, 0);
        }
    }
    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        if state.0 > 0 {
            let said = board.status(state, 0);
            level.required(0, || said);
        }
    }
}

/// A restore replaces the waits: an answer to one of them given while it is lent
/// answers nothing of the restored run, and no telling of them outlives them.
pub(crate) fn replaced_waits(root: &Gd<Node>) -> bool {
    let mut runner = StateTreeRunner::new_alloc();
    runner.set("tree_name", &"Drawn".to_variant());
    runner.set("auto_start", &false.to_variant());
    runner.set("auto_tick", &false.to_variant());
    root.get_node_as::<Node>("Hero").add_child(&runner);
    let started = runner.bind_mut().start();
    let posted = runner.bind_mut().post_event("Fight".into());
    let ticked = runner.bind_mut().tick_tree(0.1);
    let saved = runner.bind().save_state();
    let fighting = runner.bind().active_state() == "Fighting";
    let ready = started && posted && ticked && fighting && !saved.is_empty();
    let mut held = check("a_fight_is_saved_with_its_wait", ready);
    runner.bind_mut().stop();
    runner.bind_mut().start();
    let live = runner.bind().waiting_tasks("Face".into()).to_vec();
    let [given] = live[..] else {
        return check("a_calm_run_waits_once", false);
    };
    let armed = Rc::new(Cell::new(true));
    let (give, mut inside) = (Rc::clone(&armed), runner.clone());
    let hero = root.get_node_as::<AbilitySystemComponent>("Hero/AbilitySystemComponent");
    hero.signals().tag_added().connect(move |tag| {
        if tag.to_string().as_str() == "State.Combat" && give.replace(false) {
            inside.bind_mut().finish_task(given, true);
        }
    });
    let restored = runner.bind_mut().restore_state(saved.clone());
    let left = runner.bind().waiting_tasks("Face".into()).len();
    held &= check(
        "an_answer_given_during_a_restore_answers_nothing_restored",
        restored && !armed.get() && left == 1,
    );
    runner.bind_mut().stop();
    let armed = Rc::new(Cell::new(true));
    let numbers: Rc<RefCell<Vec<f64>>> = Rc::default();
    let (tell, log, mut inside) = (Rc::clone(&armed), Rc::clone(&numbers), runner.clone());
    runner.signals().task_started().connect(move |name| {
        if tell.replace(false) && inside.bind_mut().restore_state(saved.clone()) {
            *log.borrow_mut() = inside.bind().task_numbers(name).to_vec();
        }
    });
    runner.bind_mut().start();
    held &= check(
        "a_telling_of_a_replaced_wait_gives_no_numbers",
        !armed.get() && *numbers.borrow() == [2.0],
    );
    runner.bind_mut().stop();
    runner.queue_free();
    held
}

/// What each telling said: its task and its numbers.
type Tellings = Rc<RefCell<Vec<(i64, Vec<f64>)>>>;

pub(crate) fn twins(root: &Gd<Node>) -> bool {
    let mut runner = StateTreeRunner::new_alloc();
    runner.set("tree_name", &"Twins".to_variant());
    runner.set("auto_start", &false.to_variant());
    runner.set("auto_tick", &false.to_variant());
    root.get_node_as::<Node>("Hero").add_child(&runner);
    let told = Tellings::default();
    let (log, inside) = (Rc::clone(&told), runner.clone());
    runner.signals().task_started().connect(move |name| {
        let runner = inside.bind();
        let numbers = runner.task_numbers(name).to_vec();
        log.borrow_mut().push((runner.announced_task(), numbers));
    });
    let started = runner.bind_mut().start();
    let waiting = runner.bind().waiting_tasks("Face".into()).to_vec();
    let told = told.borrow().clone();
    let [first, second] = waiting[..] else {
        return check("two_of_one_name_are_told_their_own", false);
    };
    let each =
        told == [(first, vec![1.0]), (second, vec![2.0])] && runner.bind().announced_task() == -1;
    let mut held = check("two_of_one_name_are_told_their_own", started && each);
    let numbers = runner.bind().numbers_of_task(second).to_vec();
    held &= check("a_task_is_asked_by_itself", numbers == [2.0]);
    let answered = runner.bind_mut().finish_task(second, true);
    let again = runner.bind_mut().finish_task(second, true);
    let left = runner.bind().waiting_tasks("Face".into()).to_vec();
    held &= check(
        "one_of_a_name_is_answered_by_itself",
        answered && !again && left == [first],
    );
    runner.bind_mut().stop();
    runner.bind_mut().start();
    let stale = runner.bind_mut().finish_task(first, true);
    held &= check("a_task_of_a_run_gone_answers_nothing", !stale);
    runner.bind_mut().stop();
    runner.queue_free();
    held
}
