//! Running dialogues, independent of any engine.
//!
//! A dialogue is a generated state machine: one `match` over its suspension
//! points, with the branches and actions between two points written as plain
//! statements. The library here holds only what every dialogue shares: the
//! session, the prompts, the typed variables, the bounded call stack and
//! history, and the snapshot. No table of instructions is read at run time.
#![forbid(unsafe_code)]

mod given;
pub mod ids;
mod marks;
pub mod markup;
pub mod persist;
mod pick;
pub mod prompt;
pub mod run;
pub mod session;
pub mod value;

#[cfg(feature = "gas")]
pub mod bridge;

pub use given::{GivenError, MAX_GIVEN};
pub use ids::{ActorId, DialogueId, SpeakerId, StateId, VarId};
pub use prompt::{Choice, ChoiceSet, ChoiceState, Input, MAX_CHOICES, Prompt, Segment};
pub use run::{Action, DialogueError, Flow, Library, MAX_ACTIONS, ReadView, Script, Step};
pub use session::{Memory, Session};
/// Why a record of this core was refused.
pub use snapshot::SnapshotError;
pub use snapshot::{MAX_NAME, NameError};
pub use value::{Value, ValueError};
