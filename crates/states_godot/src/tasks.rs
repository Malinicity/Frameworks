//! The tasks the game is given: what each is told and how the game says it went.
//!
//! Each wait is its own, as a task of a StateTree has its own instance data and
//! is finished by itself: two of one name may be told different values.

use crate::fail;
use crate::runner::{StateTreeRunner, WAITING};
use godot::prelude::*;
use states_core::{StateId, TreeCode};

/// What the game answered while the tree was lent out.
#[derive(Clone, Copy)]
pub(crate) enum Answered {
    /// Every waiting task of this name.
    Name(u16),
    /// One by its handle, read as it is taken: a restore may replace the run.
    Wait(i64),
}

/// The wait `task_started` is telling of.
#[derive(Clone, Copy)]
pub(crate) struct Told {
    handle: i64,
    name: u16,
    state: StateId,
    task: u8,
}

/// The part of a handle that says which run it is of.
const RUNS: u32 = 0x7fff_ffff;

/// The number of the wait a handle of the run `turn` names.
pub(crate) fn wait_of(turn: u32, task: i64) -> Option<u32> {
    let here = task >> 32 == i64::from(turn & RUNS);
    let wait = u32::try_from(task & i64::from(u32::MAX)).ok();
    wait.filter(|_| here)
}

impl StateTreeRunner {
    /// What the game is given for a wait: its run and its number.
    fn handle(&self, wait: u32) -> i64 {
        (i64::from(self.turn & RUNS) << 32) | i64::from(wait)
    }

    /// The telling in course, while the run it is of has not been replaced.
    fn telling(&self) -> Option<Told> {
        self.announced
            .filter(|told| wait_of(self.turn, told.handle).is_some())
    }

    fn task_named(&self, name: &str) -> Option<u16> {
        let names = self.code.map(TreeCode::task_names)?;
        let found = names.iter().position(|held| *held == name);
        found.and_then(|at| u16::try_from(at).ok())
    }

    /// The waits for the tasks of this name, in no order. Their numbers say which opened
    /// first: a state before the ones below it.
    fn waits(&self, name: Option<u16>) -> impl Iterator<Item = (u32, StateId, u8)> + '_ {
        let waiting = self.run.iter().flat_map(|run| run.memory().waiting());
        let named = waiting.filter(move |held| Some(held.3) == name);
        named.map(|(wait, state, task, _)| (wait, state, task))
    }

    /// The wait for the task at this place, to be told of.
    pub(crate) fn told_of(&self, name: u16, state: StateId, task: u8) -> Option<Told> {
        let mut waiting = self.run.as_ref()?.memory().waiting();
        let found = waiting.find(|held| (held.1, held.2) == (state, task));
        found.map(|(wait, ..)| Told {
            handle: self.handle(wait),
            name,
            state,
            task,
        })
    }

    fn numbers_at(&self, state: StateId, task: u8) -> PackedFloat64Array {
        let numbers = self.code.map(|code| code.task_numbers(state, task));
        numbers.into_iter().flatten().copied().collect()
    }
}

#[godot_api(secondary)]
impl StateTreeRunner {
    /// Say how every waiting task of this name went.
    #[func]
    pub fn complete_task(&mut self, name: GString, succeeded: bool) -> bool {
        let Some(task) = self.task_named(&name.to_string()) else {
            fail("STATES: the tree names no such task.");
            return false;
        };
        if self.lent {
            let room = self.answered.len() < WAITING;
            if room {
                self.answered.push((Answered::Name(task), succeeded));
            }
            return room;
        }
        let run = self.run.as_mut();
        run.is_some_and(|run| run.memory_mut().complete(task, succeeded))
    }

    /// Say how one waiting task went, by what `waiting_tasks` or
    /// `announced_task` gave; the others of its name go on waiting. False when
    /// it waits no more.
    #[func]
    pub fn finish_task(&mut self, task: i64, succeeded: bool) -> bool {
        let Some(wait) = wait_of(self.turn, task) else {
            return false;
        };
        if self.lent {
            let room = self.answered.len() < WAITING;
            if room {
                self.answered.push((Answered::Wait(task), succeeded));
            }
            return room;
        }
        let run = self.run.as_mut();
        run.is_some_and(|run| run.memory_mut().complete_wait(wait, succeeded))
    }

    /// The waiting tasks of this name, one number each, a state before the ones
    /// below it. A number is of one wait: a state entered again, a restore or
    /// another run gives new ones.
    #[func]
    pub fn waiting_tasks(&self, name: GString) -> PackedInt64Array {
        let asked = self.task_named(&name.to_string());
        // Handles of one run sort as their waits do, so only the answer allocates.
        let handles = self.waits(asked).map(|held| self.handle(held.0));
        let mut found: PackedInt64Array = handles.collect();
        found.sort();
        found
    }

    /// The task `task_started` is telling of, while it is told; -1 otherwise.
    #[func]
    pub fn announced_task(&self) -> i64 {
        self.announced.map_or(-1, |told| told.handle)
    }

    /// The numbers one task is told with, in the order they are written; empty
    /// when it waits no more or has none.
    #[func]
    pub fn numbers_of_task(&self, task: i64) -> PackedFloat64Array {
        if let Some(told) = self.telling().filter(|told| told.handle == task) {
            return self.numbers_at(told.state, told.task);
        }
        let wait = wait_of(self.turn, task);
        let mut waiting = self.run.iter().flat_map(|run| run.memory().waiting());
        let found = waiting.find(|held| Some(held.0) == wait);
        found.map_or_else(PackedFloat64Array::new, |held| {
            self.numbers_at(held.1, held.2)
        })
    }

    /// The numbers the task of this name is told with: the one `task_started`
    /// is telling of, else the first of the name that waits. Empty when none of
    /// that name waits or it has none.
    #[func]
    pub fn task_numbers(&self, name: GString) -> PackedFloat64Array {
        let asked = self.task_named(&name.to_string());
        let told = self.telling().filter(|told| Some(told.name) == asked);
        let place = told.map(|told| (told.state, told.task));
        let opened = || self.waits(asked).min_by_key(|held| held.0);
        let first = || opened().map(|held| (held.1, held.2));
        let found = place.or_else(first);
        found.map_or_else(PackedFloat64Array::new, |(state, task)| {
            self.numbers_at(state, task)
        })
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
}
