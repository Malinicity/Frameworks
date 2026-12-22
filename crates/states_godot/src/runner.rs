//! The node that runs one actor's state tree.
//!
//! While the tree runs, it is lent out of the node: what the game's listeners
//! say to the node meanwhile waits and is handed over afterwards.

use crate::{fail, find};
use gas_core::identity::EntityId;
use gas_godot::{find_for_node, with_world, with_world_or_later};
use godot::classes::{INode, Node};
use godot::prelude::*;
use states_core::{
    Actor, Board, Compiled, CompiledTree, EventId, Finished, GasScope, Instance, MAX_TASKS, Report,
    StateId, TreeCode,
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
    pub(crate) run: Option<CompiledTree>,
    pub(crate) code: Option<&'static dyn TreeCode>,
    pub(crate) owner: Option<EntityId>,
    /// Whether the tree is lent out while the world runs or a state acts.
    pub(crate) lent: bool,
    stopping: bool,
    /// The dialogue tasks waiting for their dialogue to end.
    pub(crate) talking: Vec<(StateId, u8)>,
    pub(crate) dialogue_over: bool,
    posted: Vec<EventId>,
    answered: Vec<(u16, bool)>,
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
        let Some(mut run) = self.run.take() else {
            return;
        };
        self.cancel_left();
        let owner = self.owner;
        let _guard = self.base_mut();
        with_world_or_later(move |world| {
            let holdings = None;
            run.stop(&mut Actor {
                gas: world,
                owner,
                holdings,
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

    /// The running tree as bytes, empty when it cannot be saved now.
    #[func]
    pub fn save_state(&self) -> PackedByteArray {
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
        let seed = self.base().instance_id().to_i64().unsigned_abs();
        let scope = GasScope::default();
        Some(Instance::with_scope(bound, Board::default(), seed, scope))
    }

    fn leaf(&self) -> Option<StateId> {
        self.run.as_ref()?.active().last().copied()
    }

    fn name_of(&self, state: Option<StateId>) -> GString {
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

    /// Give the tree what arrived while it was lent out.
    fn hand_over(&mut self) {
        if let Some(run) = self.run.as_mut() {
            for event in self.posted.drain(..) {
                if run.post(event).is_err() {
                    fail("STATES: the event queue is full.");
                }
            }
            for (task, succeeded) in self.answered.drain(..) {
                run.memory_mut().complete(task, succeeded);
            }
        }
        if std::mem::take(&mut self.stopping) {
            self.stop();
        }
    }

    fn announce(
        &mut self,
        before: Option<StateId>,
        report: Option<Report<EventId, states_core::Failed>>,
    ) {
        self.cancel_left();
        let mut news = [None; MAX_TASKS];
        if let Some(run) = self.run.as_mut() {
            for (slot, held) in news.iter_mut().zip(run.memory_mut().news()) {
                *slot = Some(held);
            }
        }
        self.lent = true;
        for (state, task, name) in news.into_iter().flatten() {
            if name.is_none() {
                self.duty(state, task);
            }
        }
        self.lent = false;
        let after = self.leaf();
        if after.is_some() && after != before {
            let name = self.name_of(after);
            self.signals().state_changed().emit(&name);
        }
        let code = self.code;
        for (_, _, task) in news.into_iter().flatten() {
            let names = code.map(TreeCode::task_names);
            let name = task.and_then(|task| names?.get(usize::from(task)));
            if let Some(name) = name {
                self.signals().task_started().emit(&GString::from(*name));
            }
        }
        if let Some(report) = report {
            self.said(report);
        }
        self.hand_over();
    }

    /// What a tick found: an event nobody took, or the end of the tree.
    fn said(&mut self, report: Report<EventId, states_core::Failed>) {
        if let Some(event) = report.unhandled {
            let name = self
                .code
                .and_then(|code| code.event_names().get(usize::from(event.0)));
            if let Some(name) = name {
                self.signals().event_unhandled().emit(&GString::from(*name));
            }
        }
        if let Some(finished) = report.finished {
            let succeeded = finished == Finished::Succeeded;
            self.signals().finished().emit(succeeded);
        }
    }
}

#[godot_api]
impl INode for StateTreeRunner {
    fn ready(&mut self) {
        self.posted.reserve(WAITING);
        self.answered.reserve(WAITING);
        self.talking.reserve(MAX_TASKS);
        self.listen();
        if self.auto_start {
            self.start();
        }
    }

    fn process(&mut self, delta: f64) {
        if self.auto_tick {
            self.advance(delta);
        }
    }

    fn exit_tree(&mut self) {
        self.stop();
    }
}
