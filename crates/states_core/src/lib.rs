//! Hierarchical state trees, independent of any engine.
//!
//! A tree is Rust code: what it selects, enters and does is written, by hand or
//! by the compiler, as a `match` over its own states. An [`Instance`] holds
//! only what changes from one owner to another: the active path, the time each
//! level has been active, the progress of its tasks, the events that wait and
//! the seed of its draws. It reads and acts on the game through the tree's own
//! `World`, so no state here is a second copy of what another owner holds.
#![forbid(unsafe_code)]

#[cfg(feature = "gas")]
mod compiled;
mod events;
#[cfg(feature = "gas")]
mod gas;
mod instance;
mod level;
pub mod query;
mod scope;
mod select;
mod tree;

#[cfg(feature = "gas")]
pub use compiled::{
    Actor, BindError, Board, CastAt, Casts, Compiled, CompiledTree, Derived, Duty, EventId, Facts,
    Failed, Holdings, MAX_VARIABLES, Observed, Reads, Runs, Sight, StateId, TagAsks, TreeCode,
    Value, identity_of,
};
pub use events::{Events, PostError};
#[cfg(feature = "gas")]
pub use gas::{GasScope, GasTree, GasWorld};
#[cfg(feature = "gas")]
pub use gas_core::tags::Operator;
pub use instance::{
    Finished, Instance, Persist, Report, RestoreError, SaveError, StartError, Stopped, TickError,
};
pub use level::{Level, Status};
pub use scope::{Scope, ScopeError, Unscoped};
pub use select::{Selection, best, highest};
/// What a [`Persist`] tree writes and reads its record with: a game names them
/// here, as its modules depend on no other crate.
pub use snapshot::{Reader, SnapshotError, Writer};
pub use tree::{Move, Priority, Tree};

/// Levels that can be active at once.
pub const MAX_DEPTH: usize = 8;
/// Task slots of one active path.
pub const MAX_TASKS: usize = 16;
/// Events that can wait to be examined.
pub const MAX_EVENTS: usize = 16;
/// Transitions one tick can commit.
pub const MAX_CHAIN: u8 = 8;
