//! A minimal native debugger for the libraries the compiler generates.
//!
//! It drives a real process (the Godot engine loading a generated library)
//! through the operating system's debug interface and resolves positions in
//! the generated Rust source through the library's PDB. It offers exactly
//! what basic debugging needs: breakpoints at generated source lines, pause,
//! continue, step, and the context of the stop. It is not a debug protocol.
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

pub use session::Session;

mod types;
pub use types::{
    Breakpoint, Error, Frame, Launch, Local, Pass, Passage, ReceiverRole, Sink, Step, Stop,
    Writings,
};

#[cfg(not(all(windows, target_arch = "x86_64")))]
mod other;
#[cfg(not(all(windows, target_arch = "x86_64")))]
pub use other::Session;
