//! Ahead-of-time compiler from visual documents to safe Rust.
//!
//! The crate is pure: it reads immutable authoring documents and produces
//! source text and the map that ties it back to the graph. It starts no
//! process and touches no file. Building and publishing the result is the job
//! of the `builder` crate.

#![forbid(unsafe_code)]
#![deny(clippy::panic, clippy::indexing_slicing)]

mod emit;
mod input;
mod ir;
mod live;
mod lower;
mod origin;
mod refusal;
mod structure;
mod verify;

pub use emit::{Generated, SourceFile};
pub use input::Input;
pub use origin::{Map, Origin, Site, SiteId};
pub use refusal::{Reason, Refusal};

/// Compile the closure of documents in `input` to Rust source.
pub fn compile(input: &Input<'_>) -> Result<Generated, Refusal> {
    let program = lower::program(input)?;
    verify::program(&program)?;
    emit::program(&program)
}
