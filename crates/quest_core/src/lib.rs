//! Quests: what is offered, what is under way and what is done, independent
//! of any engine.
//!
//! The log hears two kinds of input: events (something happened, counted when
//! an objective names it) and levels (a number the game keeps up to date, such
//! as an item count or a tag count). Everything a game can ask of a quest is
//! one of those two, so no condition is a script.
#![forbid(unsafe_code)]

pub mod book;
#[cfg(feature = "gas")]
pub mod gas;
pub mod ids;
pub mod log;
#[cfg(feature = "inventory")]
pub mod reward;

pub use book::{
    Abandon, Book, BookBuilder, BookError, Condition, Failure, Goal, Mode, ObjectiveDef, QuestDef,
    QuestText,
};
pub use ids::{EventKey, LevelKey, MAX_OBJECTIVES, ObjectiveId, QuestId, RewardId};
pub use log::{FlowError, LoadError, Notice, QuestLog, QuestState, TurnInError};
pub use snapshot::{MAX_NAME, NameError};
