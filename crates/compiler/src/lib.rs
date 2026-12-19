//! Ahead-of-time compiler from visual documents to safe Rust.
//!
//! The crate is pure: it reads immutable authoring documents and produces
//! source text and the map that ties it back to the graph. It starts no
//! process and touches no file; it works on a thread of its own, which it
//! joins before it returns. Building and publishing the result is the job
//! of the `builder` crate.

#![forbid(unsafe_code)]
#![deny(clippy::panic, clippy::indexing_slicing)]

mod aid;
mod construct;
mod emit;
mod fnv;
mod identity;
mod input;
mod ir;
mod limits;
mod live;
mod lower;
mod native;
mod origin;
mod refusal;
mod structure;
mod tools;
// The documents the behaviour tests build, for tests of what is private here.
#[cfg(test)]
#[path = "../tests/cases/support.rs"]
mod support;
mod verify;

pub use emit::{
    BoundaryType, Contract, Declared, Export, Generated, Kept, Position, Relied, SOURCES, Seen,
    Sort, SourceFile,
};
pub use fnv::Fnv;
pub use identity::{CATALOG, SCHEMA, VERSION};
pub use input::Input;
pub use origin::{Map, Origin, ReceiverRole, Site, SiteId, Span};
pub use refusal::{Reason, Refusal, Warning};

/// The stack the compilation works on. Lowering follows chains of nodes by
/// recursion, bounded by the document; a thread of its own makes the bound a
/// matter of this number and not of the stack of whoever calls: the main
/// thread of a program may have 1 MiB. The memory is reserved, not used.
const STACK: usize = 64 * 1024 * 1024;

/// Compile the closure of documents in `input` to Rust source.
pub fn compile(input: &Input<'_>) -> Result<Generated, Refusal> {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name(String::from("compiler"))
            .stack_size(STACK)
            .spawn_scoped(scope, || {
                let program = lower::program(input)?;
                tools::check(&program)?;
                construct::check(&program)?;
                verify::program(&program)?;
                emit::program(&program)
            });
        match worker {
            Ok(running) => match running.join() {
                Ok(done) => done,
                Err(_) => Err(Refusal::internal("the compiler stopped unexpectedly")),
            },
            Err(_) => Err(Refusal::internal(
                "a thread for the compiler could not start",
            )),
        }
    })
}
