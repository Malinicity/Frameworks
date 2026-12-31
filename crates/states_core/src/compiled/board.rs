//! The game tasks of the active states: what the game was told and said.

use super::value::{self, MAX_VARIABLES, Value};
use super::{Failed, Sight, StateId};
use crate::MAX_TASKS;
use crate::level::Status;
use snapshot::{Reader, SnapshotError, Writer};

/// Bytes one open task takes in a record.
pub(super) const BYTES: usize = 2 + 1 + 2 + 1;
/// Bytes of a full set of values with their count.
pub(super) const VALUE_BYTES: usize = 1 + MAX_VARIABLES * value::BYTES;
/// The name of a task the tree asked another system to do: none.
const DUTY: u16 = u16::MAX;

#[derive(Clone, Copy, Debug)]
struct Open {
    state: StateId,
    task: u8,
    name: u16,
    result: Option<bool>,
    told: bool,
    /// Which wait this is: a state entered again waits anew. No record keeps it.
    wait: u32,
}

impl Open {
    fn said(&self) -> (StateId, u8, Option<u16>) {
        let name = (self.name != DUTY).then_some(self.name);
        (self.state, self.task, name)
    }
}

/// The pending game tasks of one instance and its local values.
#[derive(Clone, Debug, Default)]
pub struct Board {
    open: [Option<Open>; MAX_TASKS],
    /// Only what a run has written; the rest is as the tree declares it.
    values: [Option<Value>; MAX_VARIABLES],
    /// The waits opened so far, which numbers them.
    waits: u32,
}

impl Board {
    /// What a run wrote into the variable at `at`, if it did.
    pub fn value(&self, at: usize) -> Option<Value> {
        self.values.get(at).copied().flatten()
    }

    /// Write the variable at `at`. False when there is no such place.
    pub fn put(&mut self, at: usize, value: Value) -> bool {
        let held = self.values.get_mut(at);
        held.map(|held| *held = Some(value)).is_some()
    }

    /// Add to the variable at `at`, which starts as `start`.
    pub fn add(&mut self, at: usize, start: Value, amount: f64) {
        let value = match self.value(at) {
            Some(value) => value,
            None => start,
        };
        self.put(at, value.plus(amount));
    }

    /// A task of a state being entered that the host does; see `TreeCode::duty`.
    pub fn open_duty(&mut self, state: StateId, task: u8) {
        self.open(state, task, DUTY);
    }

    /// How what was asked for this task went. False when it was not waiting.
    pub fn complete_duty(&mut self, state: StateId, task: u8, ok: bool) -> bool {
        let mut open = self.open.iter_mut().flatten();
        let found = open.find(|open| {
            open.name == DUTY && open.state == state && open.task == task && open.result.is_none()
        });
        match found {
            Some(open) => {
                open.result = Some(ok);
                true
            }
            None => false,
        }
    }

    /// The number of the wait for what was asked of the host for this task,
    /// while it is not answered: a state entered again waits anew.
    pub fn duty_wait(&self, state: StateId, task: u8) -> Option<u32> {
        let mut open = self.open.iter().flatten();
        let found = open.find(|open| {
            open.name == DUTY && open.state == state && open.task == task && open.result.is_none()
        });
        found.map(|open| open.wait)
    }

    /// Have the host do what was asked for this task once more: it is told
    /// anew. Nothing for one that has ended.
    pub fn ask_again(&mut self, state: StateId, task: u8) {
        let mut open = self.open.iter_mut().flatten();
        let found = open.find(|open| {
            open.name == DUTY && open.state == state && open.task == task && open.result.is_none()
        });
        if let Some(open) = found {
            open.told = false;
        }
    }

    /// Keep what a look found: the place and how far it is, or nothing. A place
    /// that is not one, or infinitely far, is nothing. False when a variable it
    /// names has no place.
    pub fn see(&mut self, sight: Sight, found: Option<([f64; 3], f64)>) -> bool {
        let found =
            found.filter(|(place, far)| place.iter().all(|at| at.is_finite()) && far.is_finite());
        let seen = found.is_some();
        let distance = found.map_or(f64::MAX, |(_, far)| far);
        let place = found.map(|(place, _)| Value::Place(place));
        let kept = [
            (sight.into, place),
            (sight.seen, Some(Value::Flag(seen))),
            (sight.distance, Some(Value::Number(distance))),
            (sight.unseen, seen.then_some(Value::Number(0.0))),
        ];
        let mut fits = true;
        for (at, value) in kept {
            if let (Some(at), Some(value)) = (at, value) {
                fits &= self.put(usize::from(at), value);
            }
        }
        fits
    }

    /// A game task of a state being entered, by its place and name.
    pub fn open(&mut self, state: StateId, task: u8, name: u16) {
        let free = self.open.iter_mut().find(|slot| slot.is_none());
        if let Some(slot) = free {
            self.waits = self.waits.wrapping_add(1);
            *slot = Some(Open {
                state,
                task,
                name,
                result: None,
                told: false,
                wait: self.waits,
            });
        }
    }

    /// The game tasks waiting for an answer: the number of the wait, the
    /// state, the place in it and the name.
    pub fn waiting(&self) -> impl Iterator<Item = (u32, StateId, u8, u16)> + '_ {
        let open = self.open.iter().flatten();
        open.filter(|open| open.name != DUTY && open.result.is_none())
            .map(|open| (open.wait, open.state, open.task, open.name))
    }

    /// How the game says one wait went, the others of its name still waiting.
    /// False when it was not waiting.
    pub fn complete_wait(&mut self, wait: u32, ok: bool) -> bool {
        let mut open = self.open.iter_mut().flatten();
        let found =
            open.find(|open| open.wait == wait && open.name != DUTY && open.result.is_none());
        found.map(|open| open.result = Some(ok)).is_some()
    }

    pub(super) fn close(&mut self, state: StateId) {
        for slot in &mut self.open {
            if slot.is_some_and(|open| open.state == state) {
                *slot = None;
            }
        }
    }

    /// Where the task at this place of a state stands.
    pub fn status(&self, state: StateId, task: u8) -> Status<Failed> {
        let mut open = self.open.iter().flatten();
        match open.find(|open| open.state == state && open.task == task) {
            Some(Open {
                result: Some(true), ..
            }) => Status::Succeeded,
            Some(Open {
                result: Some(false),
                ..
            }) => Status::Failed(Failed { state, task }),
            _ => Status::Running,
        }
    }

    /// How the game says the tasks of this name went. False when none of them
    /// was waiting.
    pub fn complete(&mut self, name: u16, ok: bool) -> bool {
        let mut waiting = false;
        for open in self.open.iter_mut().flatten() {
            if open.name == name && name != DUTY && open.result.is_none() {
                open.result = Some(ok);
                waiting = true;
            }
        }
        waiting
    }

    /// The tasks the game has not been told of yet, told by reading them: the
    /// state, the place in it, and the name of a game task.
    pub fn news(&mut self) -> impl Iterator<Item = (StateId, u8, Option<u16>)> + '_ {
        self.open.iter_mut().flatten().filter_map(|open| {
            let new = !open.told;
            open.told = true;
            new.then(|| open.said())
        })
    }

    /// The tasks still waiting for an answer.
    pub fn pending(&self) -> impl Iterator<Item = (StateId, u8, Option<u16>)> + '_ {
        let waiting = self
            .open
            .iter()
            .flatten()
            .filter(|open| open.result.is_none());
        waiting.map(Open::said)
    }

    pub(super) fn write(&self, out: &mut Writer) {
        let open = self.open.iter().flatten();
        out.u8(open.fold(0, |count: u8, _| count.saturating_add(1)));
        for open in self.open.iter().flatten() {
            out.u16(open.state.0);
            out.u8(open.task);
            out.u16(open.name);
            out.u8(match open.result {
                None => 0,
                Some(true) => 1,
                Some(false) => 2,
            });
        }
        let written = (0u8..).zip(&self.values);
        let written = written.filter_map(|(at, value)| Some((at, (*value)?)));
        let written = written.filter(|(_, value)| !matches!(value, Value::Actor(_)));
        out.u8(written
            .clone()
            .fold(0, |count: u8, _| count.saturating_add(1)));
        for (at, value) in written {
            out.u8(at);
            value.write(out);
        }
    }

    /// What was open, already told: a restore repeats nothing.
    pub(super) fn read(
        from: &mut Reader<'_>,
        states: usize,
        names: usize,
        variables: &[(&str, Value)],
    ) -> Result<Self, SnapshotError> {
        let count = usize::from(from.u8()?);
        if count > MAX_TASKS {
            return Err(SnapshotError::Invalid);
        }
        let mut board = Self::default();
        for slot in board.open.iter_mut().take(count) {
            let state = StateId(from.u16()?);
            let task = from.u8()?;
            let name = from.u16()?;
            let result = match from.u8()? {
                0 => None,
                1 => Some(true),
                2 => Some(false),
                _ => return Err(SnapshotError::Invalid),
            };
            if usize::from(state.0) >= states || name != DUTY && usize::from(name) >= names {
                return Err(SnapshotError::Invalid);
            }
            board.waits = board.waits.wrapping_add(1);
            *slot = Some(Open {
                state,
                task,
                name,
                result,
                told: true,
                wait: board.waits,
            });
        }
        for _ in 0..from.u8()? {
            let at = usize::from(from.u8()?);
            let declared = variables.get(at).ok_or(SnapshotError::Invalid)?.1;
            let value = Value::read(from, declared)?;
            let held = board.values.get_mut(at).ok_or(SnapshotError::Invalid)?;
            if held.replace(value).is_some() {
                return Err(SnapshotError::Invalid);
            }
        }
        Ok(board)
    }
}
