//! The operating-system boundary: the process being debugged, what it reports,
//! and what the system answers about the computer.
//!
//! Safety contract. Every function here is safe to call. `unsafe` is used
//! nowhere else in the crate, only for calls into the system, and each block
//! says why it is sound. The system takes a tracer's requests from the thread
//! that started the process alone, so a [`Target`] cannot leave its thread.
//!
//! The system stops one traced thread at a time. A [`Target`] holds the whole
//! process at each event: it stops the other threads, keeps what they report
//! meanwhile, and hands that out one by one before any thread runs again.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::marker::PhantomData;
use std::path::PathBuf;

mod dwarf;
mod elf;
mod events;
#[cfg(test)]
pub(crate) mod fixtures;
mod host;
mod memory;
mod modules;
mod ptrace;
mod spawn;
mod stops;
mod threads;
mod unwind;

pub use host::{free_bytes, processes};
pub use modules::same_path;

/// The debugged process, with everything known of it. Its operations are in
/// the files of this module, by responsibility.
pub struct Target {
    /// The process id, which is the id of its first thread too.
    process: u32,
    /// Whether this value started the process, and so ends it.
    traced: bool,
    memory: File,
    /// The threads, by id, until their exit is both reaped and answered.
    threads: BTreeMap<u32, threads::Thread>,
    /// What was reported and is not handed out yet, oldest first.
    queue: VecDeque<Event>,
    /// The thread of the event that was handed out and is not answered.
    handed: Option<u32>,
    /// Whether the threads that are not held are meant to be running.
    running: bool,
    /// Whether a stop was asked for and is not reported yet.
    interrupting: bool,
    /// Whether the process was ordered to end.
    killing: bool,
    /// Whether the process ended and was reaped.
    exited: bool,
    /// Every address a trap was written at, with the byte it covers.
    traps: RefCell<BTreeMap<u64, u8>>,
    modules: modules::Modules,
    /// What is indexed of the loaded libraries, by their load bias.
    symbols: BTreeMap<u64, dwarf::Symbols>,
    /// Keeps the value on its thread: it is neither `Send` nor `Sync`.
    _thread: PhantomData<*const ()>,
}

/// One thing the debugged process reports. The whole process is held from the
/// moment it is handed out until it is resumed.
#[derive(Clone, Debug)]
pub struct Event {
    pub thread: u32,
    pub kind: EventKind,
}

#[derive(Clone, Debug)]
pub enum EventKind {
    /// The program is in place and none of it has run; `thread` is its first.
    Started,
    ThreadStarted,
    ThreadExited,
    /// A library was mapped from the file at `path`; `base` is what is added
    /// to the addresses that file states.
    Loaded {
        base: u64,
        path: PathBuf,
    },
    Unloaded {
        base: u64,
    },
    /// The thread ran a trap instruction that was written into the process;
    /// `address` is that instruction's.
    Trap {
        address: u64,
    },
    /// The thread ran the one instruction asked of it.
    Stepped,
    /// The stop asked for with [`Target::interrupt`]; `thread` is the first
    /// thread of the process. Never reported while a step is owed.
    Interrupted,
    /// The thread raised what only the process itself can answer for.
    Fault,
    /// The process ended, with its exit code or 128 plus the signal that ended
    /// it.
    Exited(u32),
}

/// Where a thread, or one frame of its stack, stands.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Registers {
    pub rip: u64,
    pub rsp: u64,
    /// The frame pointer, which locals are counted from.
    pub rbp: u64,
}
