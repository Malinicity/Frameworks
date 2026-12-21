//! Items, quests and dialogues in Godot. A game links this beside `gas_godot`,
//! installs its [`Content`] once and puts the three nodes in its scenes.

#![forbid(unsafe_code)]

mod bag;
mod content;
mod gear;
mod journal;
mod talk;

pub use bag::ItemBag;
pub use content::{Content, Talk, forget, install};
pub use journal::QuestJournal;
pub use talk::DialogueRunner;
