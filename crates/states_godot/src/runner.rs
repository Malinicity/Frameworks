//! The node that runs one actor's state tree.
//!
//! While the tree runs, it is lent out of the node: what the game's listeners
//! say to the node meanwhile waits and is handed over afterwards.

use crate::seek::{Answer, Seek};
use crate::{fail, find};
use gas_core::identity::EntityId;
use gas_godot::{find_for_node, with_world, with_world_or_later};
use godot::classes::{INode, Node};
use godot::prelude::*;
use states_core::{
    Actor, Board, Compiled, CompiledTree, Duty, EventId, GasScope, Instance, MAX_TASKS, StateId,
    TreeCode,
};

/// Events and answers that can wait while the tree is lent out.
const WAITING: usize = states_core::MAX_EVENTS;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct StateTreeRunner {
    base: Base<Node>,
    /// The name of the tree in the document.
    #[export]
    tree_name: GString,
    /// Start when the node is ready.
    #[export]
    #[init(val = true)]
    auto_start: bool,
    /// Tick every frame; otherwise the game calls `tick_tree`.
    #[export]
    #[init(val = true)]
    auto_tick: bool,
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
    pub(crate) code: Option<&'static dyn TreeCode>,
    pub(crate) owner: Option<EntityId>,
    /// Whether the tree is lent out while the world runs or a state acts.
    pub(crate) lent: bool,
    pub(crate) stopping: bool,
    /// The dialogue tasks waiting for their dialogue to end.
    pub(crate) talking: Vec<(StateId, u8)>,
    pub(crate) dialogue_over: bool,
    /// The queries its tasks wait for, the last answer of each, and the answers
    /// still to be said.
    pub(crate) seeking: Vec<Seek>,
    pub(crate) found: Vec<Answer>,
    pub(crate) heard: Vec<(&'static str, bool)>,
    /// The work the tree did itself that ended and is still to be said.
    pub(crate) ended: Vec<(StateId, bool)>,
    pub(crate) sought: u64,
    /// Whether its tree looks into the world, so it runs on the physics clock.
    physical: bool,
    pub(crate) posted: Vec<EventId>,
    pub(crate) answered: Vec<(u16, bool)>,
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
    /// No rule took the event.
    #[signal]
    pub fn event_unhandled(name: GString);
    /// Something a state does by itself ended: an action, a dialogue or a query.
    #[signal]
    pub fn task_ended(state: GString, succeeded: bool);
    /// A query answered; `query_points` has the places it found.
    #[signal]
    pub fn query_answered(name: GString, found: bool);

    /// Bind the tree by its name and start it. False when it runs already or
    /// cannot start.
    #[func]
    pub fn start(&mut self) -> bool {
        if self.lent || self.run.is_some() {
            return false;
        }
        let Some(mut run) = self.bound() else {
            return false;
        };
        match self.lend(&mut run, |run, actor| run.start(actor)) {
            Some(Ok(())) => {
                self.run = Some(run);
                self.announce(None, None);
                true
            }
            _ => {
                fail("STATES: the tree could not start.");
                false
            }
        }
    }

    /// Leave every state and give up what they hold.
    #[func]
    pub fn stop(&mut self) {
        if self.lent {
            self.stopping = true;
            return;
        }
        self.posted.clear();
        self.answered.clear();
        self.ended.clear();
        let Some(mut run) = self.run.take() else {
            return;
        };
        self.cancel_left();
        self.hide_queries();
        self.drop_seeks();
        let owner = self.owner;
        let _guard = self.base_mut();
        with_world_or_later(move |world| {
            let holdings = None;
            run.stop(&mut Actor {
                gas: world,
                owner,
                holdings,
                observed: Default::default(),
            });
        });
    }

    /// Told by the dialogue runner this node listens to.
    #[func]
    fn hear_dialogue_ended(&mut self) {
        self.dialogue_over = true;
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

    /// Run one tick. Refused when the node ticks by itself.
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

    /// The running tree as bytes, empty when it cannot be saved now.
    #[func]
    pub fn save_state(&self) -> PackedByteArray {
        if self.seeking.iter().any(|seek| !seek.by_hand()) {
            fail("STATES: a query is still looking; save again once it answers.");
            return PackedByteArray::new();
        }
        let idle = self.run.as_ref().filter(|_| !self.lent);
        match idle.map(CompiledTree::save) {
            Some(Ok(record)) => PackedByteArray::from(record.as_slice()),
            _ => {
                fail("STATES: there is no running tree to save, or it is acting.");
                PackedByteArray::new()
            }
        }
    }

    /// Put a saved run in place of this one, without repeating what it did.
    #[func]
    pub fn restore_state(&mut self, record: PackedByteArray) -> bool {
        if self.lent {
            return false;
        }
        let Some(mut run) = self.run.take().or_else(|| self.bound()) else {
            return false;
        };
        self.drop_seeks();
        let before = run.active().last().copied();
        let restored = self.lend(&mut run, |run, actor| {
            run.restore(record.as_slice(), actor).map(|_| ())
        });
        let done = matches!(restored, Some(Ok(())));
        if done || run.is_running() {
            self.run = Some(run);
        }
        if done {
            self.wait_for_restored(&self.tree_name.to_string());
            self.announce(before, None);
        } else {
            fail("STATES: the saved state was refused.");
        }
        done
    }
}

impl StateTreeRunner {
    /// A stopped instance of the tree, bound to the game's tags and to the
    /// actor the node stands under.
    fn bound(&mut self) -> Option<CompiledTree> {
        let Some(code) = find(&self.tree_name.to_string()) else {
            fail("STATES: the game has no state tree of that name.");
            return None;
        };
        let node = self.base().clone().upcast::<Node>();
        self.owner = find_for_node(&node).and_then(|component| component.bind().entity());
        let bound = with_world(|world| Compiled::bind(code, world.table()));
        let Ok(Ok(bound)) = bound else {
            fail("STATES: the tags of the tree are not declared in the game.");
            return None;
        };
        self.code = Some(code);
        self.physical = (0u16..).zip(code.state_names()).any(|(state, _)| {
            let tasks = 0..code.tasks(StateId(state));
            let mut duties =
                tasks.filter_map(|task| code.duty(StateId(state), u8::try_from(task).ok()?));
            duties.any(|duty| matches!(duty, Duty::Query(..)))
        });
        let seed = self.base().instance_id().to_i64().unsigned_abs();
        let scope = GasScope::default();
        Some(Instance::with_scope(bound, Board::default(), seed, scope))
    }

    pub(crate) fn leaf(&self) -> Option<StateId> {
        self.run.as_ref()?.active().last().copied()
    }

    pub(crate) fn name_of(&self, state: Option<StateId>) -> GString {
        let names = self.code.map(TreeCode::state_names);
        let found = state.and_then(|state| names?.get(usize::from(state.0)));
        found.map_or_else(GString::new, |name| GString::from(*name))
    }

    /// Tick the tree and say what came of it.
    fn advance(&mut self, delta: f64) -> bool {
        if self.lent {
            return false;
        }
        self.finish_talks();
        self.finish_seeks();
        let Some(mut run) = self.run.take() else {
            return false;
        };
        let before = run.active().last().copied();
        let ticked = self.lend(&mut run, |run, actor| run.tick(delta, actor));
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
        self.posted.reserve(WAITING);
        self.answered.reserve(WAITING);
        self.talking.reserve(MAX_TASKS);
        self.ended.reserve(MAX_TASKS);
        self.listen();
        if self.auto_start {
            self.start();
        }
    }

    fn process(&mut self, delta: f64) {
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
