//! The node that runs one actor's state tree.
//!
//! While the tree runs, it is lent out of the node: what the game's listeners
//! say to the node meanwhile waits and is handed over afterwards.

use crate::halt::Kept;
use crate::save::Refusal;
use crate::seek::{Answer, Seek};
use crate::signals::{Signals, Texts};
use crate::{fail, find};
use gas_core::identity::EntityId;
use gas_godot::{ProcessCallback, find_for_node, freeing, with_world};
use godot::classes::{Engine, INode, Node};
use godot::obj::Singleton;
use godot::prelude::*;
use states_core::query::Replay;
use states_core::{
    Board, Compiled, CompiledTree, Duty, EventId, GasScope, Instance, MAX_TASKS, Persist, StateId,
    Status, TreeCode, identity_of,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Events and answers that can wait while the tree is lent out.
const WAITING: usize = states_core::MAX_EVENTS;
/// Ended tasks that can wait to be said: those the host did and those of a tick.
pub(crate) const ENDED: usize = 2 * MAX_TASKS;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct StateTreeRunner {
    base: Base<Node>,
    /// The name of the tree in the document.
    #[export]
    pub(crate) tree_name: GString,
    /// Start when the node is ready.
    #[export]
    #[init(val = true)]
    auto_start: bool,
    /// Tick every frame; otherwise the game calls `tick_tree`.
    #[export]
    #[init(val = true)]
    auto_tick: bool,
    /// `Physics` runs the tree on the physics clock; a tree with a query task
    /// runs there whatever it says. Read when the tree starts.
    #[export]
    process_callback: ProcessCallback,
    /// The seed its draws start from, taken when it starts: the same seed and
    /// inputs repeat a run. With 0 it comes from where the node is in the
    /// scene, the same on every run of the scene and another for each runner.
    /// A restored record brings its own.
    #[export]
    seed: i64,
    /// The bag its states ask about and act on.
    #[export]
    pub(crate) bag: NodePath,
    /// The quest journal its states ask about and act on.
    #[export]
    pub(crate) journal: NodePath,
    /// The dialogue runner its states talk through.
    #[export]
    pub(crate) dialogue: NodePath,
    /// Draw what each query saw, in a debug build.
    #[export]
    pub(crate) show_queries: bool,
    pub(crate) shown: Option<Gd<Node>>,
    pub(crate) run: Option<CompiledTree>,
    /// Counts the runs stopped or replaced, so what was collected for one is
    /// not said once it is gone.
    pub(crate) turn: u32,
    /// A stopped run that still holds what could not be given up.
    pub(crate) kept: Rc<RefCell<Option<Kept>>>,
    pub(crate) code: Option<&'static dyn TreeCode>,
    pub(crate) owner: Option<EntityId>,
    /// Whether the tree is lent out while the world runs or a state acts.
    pub(crate) lent: bool,
    pub(crate) stopping: bool,
    /// Whether the last tick was refused for a bag or a journal gone missing.
    pub(crate) starved: bool,
    /// The dialogue tasks waiting for their dialogue to end.
    pub(crate) talking: Vec<(StateId, u8)>,
    pub(crate) dialogue_over: bool,
    /// The queries its tasks wait for, the last answer of each, and the answers
    /// still to be said.
    pub(crate) seeking: Vec<Seek>,
    pub(crate) found: Vec<Answer>,
    pub(crate) heard: Vec<(GString, bool)>,
    /// The tasks that ended and are still to be said.
    pub(crate) ended: Vec<(StateId, bool)>,
    /// The seed the run was admitted with and the queries it has had accepted.
    pub(crate) replay: Replay,
    pub(crate) tree_id: u64,
    /// Why the last save or restore did nothing.
    pub(crate) refusal: Cell<Option<Refusal>>,
    /// The frame of its clock the tree last advanced in.
    stepped: Option<u64>,
    /// Whether it runs on the physics clock, asked for or because of a query.
    physical: bool,
    pub(crate) posted: Vec<EventId>,
    pub(crate) answered: Vec<(u16, bool)>,
    pub(crate) signals_named: Signals,
    pub(crate) texts: Texts,
}

#[godot_api]
impl StateTreeRunner {
    /// The active leaf changed.
    #[signal]
    pub fn state_changed(name: GString);
    /// A task waits for the game; answer it with `complete_task`.
    #[signal]
    pub fn task_started(name: GString);
    /// The tree ended by itself.
    #[signal]
    pub fn finished(succeeded: bool);
    /// The tree failed: the state whose task failed and its place in it. Told
    /// just before `finished`.
    #[signal]
    pub fn failed(state: GString, task: i64);
    /// No rule took the event.
    #[signal]
    pub fn event_unhandled(name: GString);
    /// An event will not be examined: the tree stopped, ended or was replaced
    /// by a restore.
    #[signal]
    pub fn event_cancelled(name: GString);
    /// What a stopped or ended tree holds could not be given up. It is kept,
    /// and the next start gives it up first.
    #[signal]
    pub fn release_refused(why: GString);
    /// A task of a state succeeded or failed.
    #[signal]
    pub fn task_ended(state: GString, succeeded: bool);
    /// A query answered; `query_points` has the places it found.
    #[signal]
    pub fn query_answered(name: GString, found: bool);

    /// Bind the tree by its name and start it. False when it runs already or
    /// cannot start, such as with no bag or journal for what it reads. One that
    /// ended by itself is stopped first.
    #[func]
    pub fn start(&mut self) -> bool {
        if self.is_running() {
            return false;
        }
        if !self.supplied(None) {
            return false;
        }
        if self.run.is_some() {
            self.stop();
            // Whoever heard the stop may have started it already.
            if self.run.is_some() {
                return false;
            }
        }
        self.say_kept();
        let held = self.kept.borrow_mut().take();
        let reused = held.is_some();
        let Some(mut run) = held.map(|held| held.run).or_else(|| self.bound()) else {
            return false;
        };
        if reused {
            *run.memory_mut() = Board::default();
        }
        self.replay = Replay {
            seed: self.first_seed(),
            requests: 0,
        };
        match self.lend(&mut run, |run, actor| run.start(actor)) {
            Some(Ok(())) => {
                self.run = Some(run);
                self.announce(None, None);
                true
            }
            _ => {
                if reused {
                    self.keep_run(run);
                }
                fail("STATES: the tree could not start.");
                false
            }
        }
    }

    #[func]
    pub fn is_running(&self) -> bool {
        self.lent || self.run.as_ref().is_some_and(Instance::is_running)
    }

    /// An event for the tree to examine on its next tick.
    #[func]
    pub fn post_event(&mut self, name: GString) -> bool {
        let name = name.to_string();
        let names = self.code.map(TreeCode::event_names);
        let found = names.and_then(|names| names.iter().position(|held| *held == name));
        let Some(event) = found.and_then(|at| u16::try_from(at).ok()).map(EventId) else {
            fail("STATES: the tree names no such event.");
            return false;
        };
        if self.lent {
            let room = self.posted.len() < WAITING;
            if room {
                self.posted.push(event);
            }
            return room;
        }
        let posted = self.run.as_mut().map(|run| run.post(event));
        matches!(posted, Some(Ok(())))
    }

    /// Run one tick. Refused when the node ticks by itself, or has ticked in
    /// this frame of its clock already.
    #[func]
    pub fn tick_tree(&mut self, delta: f64) -> bool {
        if self.auto_tick {
            fail("STATES: this runner ticks by itself.");
            return false;
        }
        self.advance(delta)
    }

    /// Say how the waiting tasks of this name went.
    #[func]
    pub fn complete_task(&mut self, name: GString, succeeded: bool) -> bool {
        let name = name.to_string();
        let names = self.code.map(TreeCode::task_names);
        let found = names.and_then(|names| names.iter().position(|held| *held == name));
        let Some(task) = found.and_then(|at| u16::try_from(at).ok()) else {
            fail("STATES: the tree names no such task.");
            return false;
        };
        if self.lent {
            let room = self.answered.len() < WAITING;
            if room {
                self.answered.push((task, succeeded));
            }
            return room;
        }
        let run = self.run.as_mut();
        run.is_some_and(|run| run.memory_mut().complete(task, succeeded))
    }

    /// The names of the tasks waiting for the game, such as after a restore.
    #[func]
    pub fn pending_tasks(&self) -> PackedStringArray {
        let mut out = PackedStringArray::new();
        let (Some(run), Some(code)) = (self.run.as_ref(), self.code) else {
            return out;
        };
        for (_, _, task) in run.memory().pending() {
            let names = code.task_names();
            if let Some(name) = task.and_then(|task| names.get(usize::from(task))) {
                out.push(&GString::from(*name));
            }
        }
        out
    }

    /// The name of the active leaf, empty when stopped.
    #[func]
    pub fn active_state(&self) -> GString {
        self.name_of(self.leaf())
    }

    /// The names of the active states, the root first; empty when stopped.
    #[func]
    pub fn active_path(&self) -> PackedStringArray {
        let active = self.run.as_ref().map(|run| run.active());
        let states = active.into_iter().flatten();
        states.map(|state| self.name_of(Some(*state))).collect()
    }

    /// Seconds the active leaf has been active.
    #[func]
    pub fn state_time(&self) -> f64 {
        let run = self.run.as_ref();
        let mut seconds = 0.0;
        let level = |run: &CompiledTree| run.elapsed(run.active().len().checked_sub(1)?);
        if let Some(held) = run.and_then(level) {
            seconds = held;
        }
        seconds
    }

    /// The places the last answer of the query of this name found, best first;
    /// in a flat world their third number is zero.
    #[func]
    pub fn query_points(&self, name: GString) -> PackedVector3Array {
        self.places(&name.to_string())
    }

    /// Ask a query outside the tree; `query_answered` says when it is done.
    /// False when the tree does not run or this query is already asked.
    #[func]
    pub fn request_query(&mut self, name: GString) -> bool {
        self.ask(&name.to_string())
    }

    /// Drop a query asked by hand that has not answered.
    #[func]
    pub fn cancel_query(&mut self, name: GString) -> bool {
        self.drop_ask(&name.to_string())
    }

    /// "looking", then "ranked", "empty" or why it failed; empty if never asked.
    #[func]
    pub fn query_answer(&self, name: GString) -> GString {
        GString::from(self.answer_of(&name.to_string()))
    }
}

impl StateTreeRunner {
    /// A stopped instance of the tree, bound to the game's tags and to the
    /// actor the node stands under.
    pub(crate) fn bound(&mut self) -> Option<CompiledTree> {
        let Some(code) = find(&self.tree_name.to_string()) else {
            fail("STATES: the game has no state tree of that name.");
            return None;
        };
        let node = self.base().clone().upcast::<Node>();
        self.owner = find_for_node(&node).and_then(|component| component.bind().entity());
        let library = gas_godot::library();
        let effect = |name: &str| library.as_ref()?.find_effect(name).cloned();
        let bound = with_world(|world| Compiled::bind_with(code, world.table(), &effect));
        let Ok(Ok(bound)) = bound else {
            fail("STATES: the game does not declare the tags or effects of the tree.");
            return None;
        };
        self.code = Some(code);
        self.texts = Texts::of(code);
        self.tree_id = bound.identity().0;
        let asks = (0u16..).zip(code.state_names()).any(|(state, _)| {
            let tasks = 0..code.tasks(StateId(state));
            let mut duties =
                tasks.filter_map(|task| code.duty(StateId(state), u8::try_from(task).ok()?));
            duties.any(|duty| matches!(duty, Duty::Query(..)))
        });
        self.physical = asks || self.process_callback == ProcessCallback::Physics;
        let seed = self.first_seed();
        let scope = GasScope::default();
        Some(Instance::with_scope(bound, Board::default(), seed, scope))
    }

    /// The seed a run starts from: the one set, or the node's path for 0.
    fn first_seed(&self) -> u64 {
        match self.seed.cast_unsigned() {
            0 => identity_of(&self.base().get_path().to_string()),
            seed => seed,
        }
    }

    pub(crate) fn leaf(&self) -> Option<StateId> {
        self.run.as_ref()?.active().last().copied()
    }

    /// Keep for the saying the tasks of the last tick that no other system did:
    /// those of the game, the waits and the writes.
    fn note_ended(&mut self, run: &CompiledTree) {
        let Some(code) = self.code else {
            return;
        };
        for (state, task, status) in run.ended_tasks() {
            if code.duty(state, task).is_none() && self.ended.len() < ENDED {
                self.ended.push((state, status == Status::Succeeded));
            }
        }
    }

    /// Whether this frame of its clock is still free, taking it.
    fn take_step(&mut self) -> bool {
        let engine = Engine::singleton();
        let frame = if self.physical {
            engine.get_physics_frames()
        } else {
            engine.get_process_frames()
        };
        self.stepped.replace(frame) != Some(frame)
    }

    /// Tick the tree and say what came of it.
    fn advance(&mut self, delta: f64) -> bool {
        // Refused before anything moves: the run stays as it was.
        if self.lent || self.run.is_none() || !self.still_supplied() {
            return false;
        }
        if !self.take_step() {
            fail("STATES: this frame has advanced the tree already.");
            return false;
        }
        self.finish_talks();
        self.finish_seeks();
        let Some(mut run) = self.run.take() else {
            return false;
        };
        let before = run.active().last().copied();
        let ticked = self.lend(&mut run, |run, actor| run.tick(delta, actor));
        if ticked.is_some() {
            self.note_ended(&run);
        }
        self.run = Some(run);
        match ticked {
            Some(Ok(report)) => {
                self.announce(before, Some(report));
                true
            }
            _ => {
                fail("STATES: the tick was refused.");
                self.announce(before, None);
                false
            }
        }
    }
}

#[godot_api]
impl INode for StateTreeRunner {
    fn ready(&mut self) {
        freeing::guard(&mut self.base_mut());
        self.posted.reserve(WAITING);
        self.answered.reserve(WAITING);
        self.talking.reserve(MAX_TASKS);
        self.ended.reserve(ENDED);
        self.listen();
        if self.auto_start {
            self.start();
        }
    }

    fn process(&mut self, delta: f64) {
        self.say_kept();
        if self.auto_tick && !self.physical && self.is_running() {
            self.advance(delta);
        }
    }

    fn physics_process(&mut self, delta: f64) {
        if self.auto_tick && self.physical && self.is_running() {
            self.advance(delta);
        } else if self.seeking.iter().any(Seek::by_hand) {
            self.finish_seeks();
            self.say_ended();
            self.say_answered();
        }
    }

    fn exit_tree(&mut self) {
        self.stop();
    }
}
