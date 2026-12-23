//! One running tree: its life, its time and its ticks.

use crate::events::{Events, PostError};
use crate::level::{Status, Task};
use crate::scope::{Scope, ScopeError, Unscoped};
use crate::select::Selection;
use crate::tree::{Move, Priority, Tree};
use crate::{MAX_CHAIN, MAX_DEPTH, MAX_TASKS};
use core::error::Error;
use core::fmt;

mod commit;
mod persist;

pub use persist::{Persist, RestoreError, SaveError};

fn started(refused: TickError) -> StartError {
    match refused {
        TickError::Depth => StartError::Depth,
        TickError::Tasks => StartError::Tasks,
        TickError::Scope(why) => StartError::Scope(why),
        _ => StartError::ChainLimit,
    }
}

/// Why an instance did not start. It is left stopped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartError {
    Running,
    NoPath,
    Depth,
    Tasks,
    ChainLimit,
    Scope(ScopeError),
}

impl fmt::Display for StartError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Running => "the instance is running already",
            Self::NoPath => "no path of the tree was eligible",
            Self::Depth => "the chosen path is empty or too deep",
            Self::Tasks => "the chosen path needs more task slots than there are",
            Self::ChainLimit => "too many transitions followed one another",
            Self::Scope(_) => "the scope of the path was refused",
        })
    }
}

impl Error for StartError {}

/// Why a tick did not run to its end.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TickError {
    Stopped,
    /// The elapsed time is negative or not finite. Nothing changed.
    Delta,
    /// The chosen path is empty or too deep, or its target is not on it.
    Depth,
    /// The chosen path needs more task slots than there are, or a task was run
    /// in a slot its state does not declare.
    Tasks,
    /// One more transition than a tick can commit was eligible. The path of the
    /// last one committed stays.
    ChainLimit,
    /// A transition was chosen and its scope refused. The path it would have
    /// left stays, with what it holds; the time was admitted.
    Scope(ScopeError),
}

impl fmt::Display for TickError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Stopped => "the instance is not running",
            Self::Delta => "the elapsed time is negative or not finite",
            Self::Depth => "the chosen path is empty or too deep",
            Self::Tasks => "a task slot is over the limit or was not declared",
            Self::ChainLimit => "too many transitions followed one another",
            Self::Scope(_) => "the scope of the path was refused",
        })
    }
}

impl Error for TickError {}

/// How a tree ended by itself.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Finished<F> {
    Succeeded,
    Failed(F),
}

/// What a tick did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Report<E, F> {
    pub transitions: u8,
    /// An event no rule took, now dropped.
    pub unhandled: Option<E>,
    pub finished: Option<Finished<F>>,
    /// Why a finished tree could not give up a scope; it is still held.
    pub kept: Option<ScopeError>,
}

/// What stopping hands back.
#[derive(Debug)]
pub struct Stopped<E> {
    /// The events that were not examined.
    pub events: Events<E>,
    /// Why a scope could not be given up; it is still held, and the next
    /// start gives it up first.
    pub kept: Option<ScopeError>,
}

/// One owner's run of a tree. All of its storage is its own and fixed, so a
/// tick asks the heap for nothing.
pub struct Instance<T: Tree, S: Scope<T> = Unscoped> {
    tree: T,
    scope: S,
    memory: T::Memory,
    seed: u64,
    /// The active path, root first. Empty when stopped.
    active: &'static [T::State],
    elapsed: [f64; MAX_DEPTH],
    /// The levels whose tasks have had no pass yet.
    fresh: [bool; MAX_DEPTH],
    /// What each level came to in the last pass.
    outcomes: [Status<T::Failure>; MAX_DEPTH],
    /// The task slots of the active path, those of the root first.
    tasks: [Task<T::Failure>; MAX_TASKS],
    /// The task slots that ended in the last pass, one bit each.
    closed: u32,
    events: Events<T::Event>,
}

impl<T: Tree> Instance<T> {
    /// An instance of a tree whose states hold nothing.
    pub fn new(tree: T, memory: T::Memory, seed: u64) -> Self {
        Self::with_scope(tree, memory, seed, Unscoped)
    }
}

impl<T: Tree, S: Scope<T>> Instance<T, S> {
    pub fn with_scope(tree: T, memory: T::Memory, seed: u64, scope: S) -> Self {
        Self {
            tree,
            scope,
            memory,
            seed,
            active: &[],
            elapsed: [0.0; MAX_DEPTH],
            fresh: [false; MAX_DEPTH],
            outcomes: [Status::Running; MAX_DEPTH],
            tasks: [Task::default(); MAX_TASKS],
            closed: 0,
            events: Events::default(),
        }
    }

    /// The tree this instance runs.
    pub fn tree(&self) -> &T {
        &self.tree
    }

    pub fn memory(&self) -> &T::Memory {
        &self.memory
    }

    /// The local values, to take in what the game says between ticks.
    pub fn memory_mut(&mut self) -> &mut T::Memory {
        &mut self.memory
    }

    pub fn is_running(&self) -> bool {
        !self.active.is_empty()
    }

    /// The active path, root first. Empty when stopped.
    pub fn active(&self) -> &[T::State] {
        self.active
    }

    /// Seconds the level at `depth` has been active.
    pub fn elapsed(&self, depth: usize) -> Option<f64> {
        self.elapsed.get(..self.active.len())?.get(depth).copied()
    }

    /// Select the first path and enter it.
    pub fn start(&mut self, world: &mut T::World<'_>) -> Result<(), StartError> {
        if !self.active.is_empty() {
            return Err(StartError::Running);
        }
        self.tree.observe(world);
        let mut select = self.selection(None, &self.outcomes);
        let chosen = self.tree.start(&mut select, world);
        let seed = select.seed;
        let chosen = chosen.ok_or(StartError::NoPath)?;
        self.commit(chosen, world).map_err(started)?;
        self.seed = seed;
        let mut followed = 0;
        let chained = self.chain(&mut followed, world);
        chained.map_err(|refused| match self.leave(world) {
            Some(kept) => StartError::Scope(kept),
            None => started(refused),
        })
    }

    /// The tasks that ended in the last tick, root first: each is named by one
    /// tick only.
    pub fn ended_tasks(&self) -> impl Iterator<Item = (T::State, u8, Status<T::Failure>)> + '_ {
        let slots = self.active.iter().flat_map(|state| {
            let count = self.tree.tasks(*state);
            (0..count).filter_map(|task| Some((*state, u8::try_from(task).ok()?)))
        });
        let held = slots.zip(&self.tasks).enumerate();
        held.filter_map(|(slot, ((state, task), held))| {
            (self.closed & 1 << slot != 0).then_some((state, task, held.status))
        })
    }

    /// Take the events that were not examined, to report them cancelled.
    pub fn cancel_events(&mut self) -> Events<T::Event> {
        core::mem::take(&mut self.events)
    }

    /// Queue an event for a later tick.
    pub fn post(&mut self, event: T::Event) -> Result<(), PostError<T::Event>> {
        if self.active.is_empty() {
            return Err(PostError::Stopped(event));
        }
        self.events.push(event).map_err(PostError::Full)
    }

    /// Admit `delta` seconds, follow the rules and run the tasks.
    pub fn tick(
        &mut self,
        delta: f64,
        world: &mut T::World<'_>,
    ) -> Result<Report<T::Event, T::Failure>, TickError> {
        self.closed = 0;
        if self.active.is_empty() {
            return Err(TickError::Stopped);
        }
        if !(delta.is_finite() && delta >= 0.0) {
            return Err(TickError::Delta);
        }
        for seconds in self.elapsed.iter_mut().take(self.active.len()) {
            *seconds = (*seconds + delta).min(f64::MAX);
        }
        self.tree.observe(world);
        let event = self.events.front();
        let mut report = Report {
            transitions: 0,
            unhandled: None,
            finished: None,
            kept: None,
        };
        match self.choose(event, world) {
            Some((chosen, seed)) => {
                let consumes = chosen.by_event;
                self.commit(chosen, world)?;
                self.seed = seed;
                if consumes {
                    self.events.next();
                }
                report.transitions = 1;
                self.chain(&mut report.transitions, world)?;
            }
            None => {
                if event.is_some() {
                    report.unhandled = self.events.next();
                }
                if let Some(finished) = self.ended() {
                    report.kept = self.leave(world);
                    report.finished = Some(finished);
                    return Ok(report);
                }
            }
        }
        self.pass(delta, world)?;
        Ok(report)
    }

    /// Leave every level, leaf first, and hand back the events not examined.
    pub fn stop(&mut self, world: &mut T::World<'_>) -> Stopped<T::Event> {
        let kept = self.leave(world);
        Stopped {
            events: self.cancel_events(),
            kept,
        }
    }

    fn selection<'a>(
        &'a self,
        event: Option<T::Event>,
        outcomes: &'a [Status<T::Failure>],
    ) -> Selection<'a, T> {
        Selection {
            active: self.active,
            elapsed: &self.elapsed,
            outcomes,
            event,
            seed: self.seed,
        }
    }

    /// The first rule that applies, and the seed its choice leaves.
    fn choose(
        &self,
        event: Option<T::Event>,
        world: &T::World<'_>,
    ) -> Option<(Move<T::State>, u64)> {
        Priority::ORDER.iter().find_map(|priority| {
            let mut select = self.selection(event, &self.outcomes);
            let chosen = self
                .tree
                .transition(*priority, &mut select, &self.memory, world);
            chosen.map(|chosen| (chosen, select.seed))
        })
    }

    /// Follow the immediate edges, counting on from `transitions`.
    fn chain(&mut self, transitions: &mut u8, world: &mut T::World<'_>) -> Result<(), TickError> {
        loop {
            self.tree.observe(world);
            let quiet = [Status::Running; MAX_DEPTH];
            let mut select = self.selection(None, &quiet);
            let chosen = self.tree.immediate(&mut select, &self.memory, world);
            let seed = select.seed;
            let Some(chosen) = chosen else {
                return Ok(());
            };
            if *transitions == MAX_CHAIN {
                return Err(TickError::ChainLimit);
            }
            self.commit(chosen, world)?;
            self.seed = seed;
            *transitions += 1;
        }
    }

    /// How the root ended, when it did.
    fn ended(&self) -> Option<Finished<T::Failure>> {
        match self.outcomes.first()? {
            Status::Running => None,
            Status::Succeeded => Some(Finished::Succeeded),
            Status::Failed(why) => Some(Finished::Failed(*why)),
        }
    }
}
