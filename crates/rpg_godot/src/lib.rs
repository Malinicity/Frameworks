//! Items, quests and dialogues in Godot. A game links this beside `gas_godot`,
//! installs its [`Content`] once and puts the three nodes in its scenes.

#![forbid(unsafe_code)]

mod act;
mod bag;
mod content;
mod gear;
mod journal;
mod talk;

pub use act::{ability_of, aim, perform};
pub use bag::ItemBag;
pub use content::{Content, InstallError, Talk, forget_game, install_game};
pub use journal::QuestJournal;
pub use talk::DialogueRunner;
