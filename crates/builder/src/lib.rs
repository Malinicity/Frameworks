//! The native side of the compiler: it takes generated source, builds it
//! with Cargo, and keeps the resulting libraries as generations that can be
//! activated, recovered and replaced without losing the last good one.
//!
//! Compiling is pure and lives in `compiler`; everything here touches the
//! disk or starts a process.

#![forbid(unsafe_code)]
#![deny(clippy::panic, clippy::indexing_slicing)]

mod bridge;
mod catalog;
mod development;
mod environment;
mod export;
mod install;
mod json;
mod manifest;
mod paths;
mod probe;
mod project;
mod report;
mod run;
mod store;
#[cfg(test)]
mod tests;

pub use bridge::{Ask, Reply, ask, connect};
pub use catalog::{Scripts, Snapshot, refresh, refresh_scripts, stored, stored_scripts};
pub use development::add_development;
pub use environment::{
    CheckReport, Component, Finding, FindingKind, Purpose, Step, check, ignored_variables, prove,
    set_up, tools_in_use,
};
pub use export::{ExportError, Order, Receipt, export_checked};
pub use install::{
    Installed, Project, RESOURCE, discard, install, install_for_run, install_tools, published,
    remove_tools, sandbox,
};
pub use project::{
    Asset, Edit, Held, IGNORED, Migration, Preset, SceneNode, Scenes, Use, actions, import,
    imported, is_scene, is_skipped, migration, never_imported, presets, project_files,
};
pub use report::{Diagnostic, Level, Located, Place, Report};
pub use run::{Failure, Output};
pub use store::{Built, CommitGate, Generation, Profile, Recovery, Spent, Store, StoreError};
