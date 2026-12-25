//! A minimal native debugger for the libraries the compiler generates.
//!
//! It drives a real process (the Godot engine loading a generated library)
//! through the operating system's debug interface and resolves positions in
//! the generated Rust source through the library's PDB. It offers exactly
//! what basic debugging needs: breakpoints at generated source lines, pause,
//! continue, step, and the context of the stop. It is not a debug protocol.
//!
//! Several games can be debugged at once, each through a [`Session`] of its
//! own that is started and driven by a thread of its own: the system hands a
//! process's events only to the thread that started it, so what one session
//! holds, steps or ends is never another's. A session reaches only the process
//! it started on this machine; nothing listens and nothing can attach to it.
//!
//! All operating-system access lives in `sys`, the only module with `unsafe`
//! code; everything built on it is safe Rust. On targets other than Windows
//! x86_64 a session cannot be started and says so.

#![deny(unsafe_code)]
#![deny(clippy::panic, clippy::indexing_slicing)]

#[cfg(all(windows, target_arch = "x86_64"))]
mod passes;
mod session;
#[cfg(all(windows, target_arch = "x86_64"))]
#[allow(unsafe_code)]
mod sys;
#[cfg(all(windows, target_arch = "x86_64"))]
mod watch;

#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
mod profile;
#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
mod waits;

#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
mod shown;

#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
mod inspect;

pub use inspect::{AbilitySystem, Inspecting, Inspection, InspectionSink, Listing, Part};
pub use profile::{Cost, FunctionCost, NodeCost, Profile, ProfileSink, export_rows, merged};
pub use shown::{Lived, Recorded, Shown};
pub use waits::{Continuation, WaitEvent, WaitKind, WaitSink, Waiting};

pub use session::Session;

mod types;
pub use types::{
    Breakpoint, Error, Frame, Judge, Launch, Local, Operation, Operations, Pass, Passage, Process,
    ReceiverRole, Sink, Step, Stop, Writings,
};

#[cfg(all(windows, target_arch = "x86_64"))]
pub use sys::{free_bytes, processes};

#[cfg(not(all(windows, target_arch = "x86_64")))]
mod other;
#[cfg(not(all(windows, target_arch = "x86_64")))]
pub use other::{Session, free_bytes, processes};
