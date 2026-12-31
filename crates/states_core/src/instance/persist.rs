//! Saving a running tree without touching it, and putting one back without
//! repeating what it did.

use super::{Instance, TickError};
use crate::events::Events;
use crate::level::{Status, Task};
use crate::scope::{Scope, ScopeError};
use crate::tree::Tree;
use crate::{MAX_DEPTH, MAX_EVENTS, MAX_TASKS};
use core::error::Error;
use core::fmt;
use snapshot::{HEADER, Reader, SnapshotError, Writer};

/// `STS1`, the kind of a saved state tree.
const KIND: u32 = u32::from_le_bytes(*b"STS1");
const VERSION: u16 = 1;

/// A tree whose instances can be saved. Everything it writes is data of its
/// own: no handle, receipt or derived reading.
pub trait Persist: Tree {
    /// The stable identity of the tree, then a hash that changes with anything
    /// that changes what a saved record means.
    fn identity(&self) -> (u64, u64);
    /// The most bytes one event, one failure and the memory take.
    const EVENT_BYTES: usize;
    const FAILURE_BYTES: usize;
    const MEMORY_BYTES: usize;
    /// The largest record of this tree.
    const LIMIT: usize = HEADER
        + 8
        + 8
        + 1
        + 2
        + MAX_DEPTH * (2 + 8 + 1 + 1)
        + MAX_TASKS * (2 + Self::FAILURE_BYTES)
        + Self::MEMORY_BYTES
        + 8
        + 1
        + MAX_EVENTS * Self::EVENT_BYTES;

    fn state_id(&self, state: Self::State) -> u16;
    /// The whole path to the state `leaf` names.
    fn path(&self, leaf: u16) -> Option<&'static [Self::State]>;
    fn write_event(&self, event: Self::Event, out: &mut Writer);
    fn read_event(&self, from: &mut Reader<'_>) -> Result<Self::Event, SnapshotError>;
    fn write_failure(&self, failure: Self::Failure, out: &mut Writer);
    fn read_failure(&self, from: &mut Reader<'_>) -> Result<Self::Failure, SnapshotError>;
    fn write_memory(&self, memory: &Self::Memory, out: &mut Writer);
    fn read_memory(&self, from: &mut Reader<'_>) -> Result<Self::Memory, SnapshotError>;
}

/// Why nothing was saved.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SaveError {
    Stopped,
    Record(SnapshotError),
}

impl fmt::Display for SaveError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Stopped => "the instance is not running",
            Self::Record(_) => "the record could not be written",
        })
    }
}

impl Error for SaveError {}

/// Why nothing was restored. The instance is as it was.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RestoreError {
    Record(SnapshotError),
    /// The record is of another tree.
    Tree,
    /// The tree of this identity changed since the record was written.
    Changed(u64),
    /// The record names no path of the tree.
    Path,
    Scope(ScopeError),
}

impl fmt::Display for RestoreError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Record(_) => "the record is damaged or not valid",
            Self::Tree => "the record is of another tree",
            Self::Changed(_) => "the tree changed since the record was written",
            Self::Path => "the record names no path of the tree",
            Self::Scope(_) => "the scope of the saved path was refused",
        })
    }
}

impl RestoreError {
    /// Whether the record is of a build that means something else by it: a
    /// changed tree or another record version.
    pub fn is_incompatible(&self) -> bool {
        matches!(
            self,
            Self::Changed(_) | Self::Record(SnapshotError::Version)
        )
    }
}

impl Error for RestoreError {}

impl From<SnapshotError> for RestoreError {
    fn from(error: SnapshotError) -> Self {
        Self::Record(error)
    }
}

/// A record read and checked, not yet applied.
struct Saved<T: Tree> {
    path: &'static [T::State],
    elapsed: [f64; MAX_DEPTH],
    fresh: [bool; MAX_DEPTH],
    tasks: [Task<T::Failure>; MAX_TASKS],
    memory: T::Memory,
    seed: u64,
    events: Events<T::Event>,
}

impl<T: Persist, S: Scope<T>> Instance<T, S> {
    /// The running tree as a record. Nothing changes.
    pub fn save(&self) -> Result<Vec<u8>, SaveError> {
        let leaf = *self.active.last().ok_or(SaveError::Stopped)?;
        let short = |count: usize| {
            u8::try_from(count).map_err(|_| SaveError::Record(SnapshotError::TooLarge))
        };
        let mut out = Writer::new(KIND, VERSION);
        let (tree, hash) = self.tree.identity();
        out.u64(tree);
        out.u64(hash);
        out.u8(short(self.active.len())?);
        out.u16(self.tree.state_id(leaf));
        let mut tasks = self.tasks.iter();
        let levels = self.elapsed.iter().zip(&self.fresh);
        for (state, (elapsed, fresh)) in self.active.iter().zip(levels) {
            let count = self.tree.tasks(*state);
            out.u16(self.tree.state_id(*state));
            out.u64(elapsed.to_bits());
            out.bool(*fresh);
            out.u8(short(count)?);
            for task in tasks.by_ref().take(count) {
                match task.status {
                    Status::Running => match task.drawn {
                        Some(seconds) => {
                            out.u8(3);
                            out.u64(seconds.to_bits());
                        }
                        None => out.u8(0),
                    },
                    Status::Succeeded => out.u8(1),
                    Status::Failed(why) => {
                        out.u8(2);
                        self.tree.write_failure(why, &mut out);
                    }
                }
                out.bool(task.required);
            }
        }
        self.tree.write_memory(&self.memory, &mut out);
        out.u64(self.seed);
        out.u8(short(self.events.waiting().count())?);
        for event in self.events.waiting() {
            self.tree.write_event(event, &mut out);
        }
        let record = out.finish().map_err(SaveError::Record)?;
        if record.len() > T::LIMIT {
            return Err(SaveError::Record(SnapshotError::TooLarge));
        }
        Ok(record)
    }

    /// Put the saved run in place of this one. Levels both have keep what they
    /// hold; the others are left and the saved ones are held without being
    /// entered. Hands back the events that were waiting here.
    pub fn restore(
        &mut self,
        record: &[u8],
        world: &mut T::World<'_>,
    ) -> Result<Events<T::Event>, RestoreError> {
        let saved = self.read(record)?;
        let shared = self.active.iter().zip(saved.path);
        let keep = shared.take_while(|(held, next)| held == next).count();
        let entering = saved.path.get(keep..).ok_or(RestoreError::Path)?;
        let change = self
            .scope
            .exchange(&self.tree, keep, entering, world)
            .map_err(RestoreError::Scope)?;
        self.retire(keep, world);
        self.active = saved.path;
        self.elapsed = saved.elapsed;
        self.fresh = saved.fresh;
        self.tasks = saved.tasks;
        self.closed = 0;
        self.memory = saved.memory;
        self.seed = saved.seed;
        let dropped = core::mem::replace(&mut self.events, saved.events);
        // The layout was checked as it was read: it settles.
        let settled: Result<(), TickError> = self.settle();
        self.scope.publish(change, world);
        settled.map_err(|_| RestoreError::Path)?;
        Ok(dropped)
    }

    fn read(&self, record: &[u8]) -> Result<Saved<T>, RestoreError> {
        let mut from = Reader::open(record, KIND, VERSION, T::LIMIT)?;
        let (tree, hash) = self.tree.identity();
        if from.u64()? != tree {
            return Err(RestoreError::Tree);
        }
        if from.u64()? != hash {
            return Err(RestoreError::Changed(tree));
        }
        let depth = usize::from(from.u8()?);
        let path = self.tree.path(from.u16()?);
        let path = path.filter(|path| path.len() == depth && depth <= MAX_DEPTH);
        let path = path.ok_or(RestoreError::Path)?;
        let mut elapsed = [0.0; MAX_DEPTH];
        let mut fresh = [false; MAX_DEPTH];
        let mut tasks = [Task::default(); MAX_TASKS];
        let mut slots = tasks.iter_mut();
        let levels = elapsed.iter_mut().zip(&mut fresh);
        for (state, (seconds, first_pass)) in path.iter().zip(levels) {
            if from.u16()? != self.tree.state_id(*state) {
                return Err(RestoreError::Path);
            }
            *seconds = f64::from_bits(from.u64()?);
            if !(seconds.is_finite() && *seconds >= 0.0) {
                return Err(SnapshotError::Invalid.into());
            }
            *first_pass = from.bool()?;
            let count = usize::from(from.u8()?);
            if count != self.tree.tasks(*state) {
                return Err(SnapshotError::Invalid.into());
            }
            for _ in 0..count {
                let slot = slots.next().ok_or(SnapshotError::Invalid)?;
                slot.status = match from.u8()? {
                    0 => Status::Running,
                    1 => Status::Succeeded,
                    2 => Status::Failed(self.tree.read_failure(&mut from)?),
                    // Running a wait whose seconds were drawn.
                    3 => {
                        slot.drawn = Some(f64::from_bits(from.u64()?));
                        Status::Running
                    }
                    _ => return Err(SnapshotError::Invalid.into()),
                };
                slot.required = from.bool()?;
            }
        }
        let memory = self.tree.read_memory(&mut from)?;
        let seed = from.u64()?;
        let count = usize::from(from.u8()?);
        if count > MAX_EVENTS {
            return Err(SnapshotError::Invalid.into());
        }
        let mut events = Events::default();
        for _ in 0..count {
            let event = self.tree.read_event(&mut from)?;
            events.push(event).map_err(|_| SnapshotError::Invalid)?;
        }
        from.end()?;
        Ok(Saved {
            path,
            elapsed,
            fresh,
            tasks,
            memory,
            seed,
            events,
        })
    }
}
