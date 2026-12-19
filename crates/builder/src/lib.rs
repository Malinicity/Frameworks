//! The native side of the compiler: it takes generated source, builds it
//! with Cargo, and keeps the resulting libraries as generations that can be
//! activated, recovered and replaced without losing the last good one.
//!
//! Compiling is pure and lives in `compiler`; everything here touches the
//! disk or starts a process.

#![forbid(unsafe_code)]
#![deny(clippy::panic, clippy::indexing_slicing)]

mod environment;
mod install;
mod json;
mod manifest;
mod paths;
mod probe;
mod report;
mod run;
mod store;
#[cfg(test)]
mod tests;

pub use environment::{
    CheckReport, Component, Finding, FindingKind, Purpose, Step, check, prove, set_up,
};
pub use install::{Installed, Project, RESOURCE, install, install_for_run, sandbox};
pub use report::{Diagnostic, Level, Located, Place, Report};
pub use run::{Failure, Output};
pub use store::{Built, CommitGate, Generation, Profile, Recovery, Spent, Store, StoreError};
