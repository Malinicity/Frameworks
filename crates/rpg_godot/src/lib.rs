//! Items, quests and dialogues in Godot. A game links this beside `gas_godot`,
//! installs its [`Content`] once and puts the three nodes in its scenes, and
//! [`ItemGrid`] where a screen shows a bag.

#![forbid(unsafe_code)]

mod act;
mod bag;
mod content;
mod gear;
mod grid;
mod journal;
mod talk;

pub use act::{ability_of, aim, perform};
pub use bag::{ItemBag, Trade, TradeRefusal, trade};
pub use content::{Content, InstallError, Talk, forget_game, install_game};
pub use grid::ItemGrid;
pub use inventory_core::{ItemId, ItemProtoId, Need, Offer, TradeError, TradeLine};
pub use journal::QuestJournal;
pub use talk::DialogueRunner;
