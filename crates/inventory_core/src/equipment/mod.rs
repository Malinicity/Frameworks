//! Wearing items: what an item gives its owner in `gas_core`, and the
//! receipt that takes exactly that away again.

mod grants;
mod kit;
mod persist;
mod wear;

pub use grants::{Bundle, GrantRefusal, Grants, Kind, UndoError};
pub use kit::{Consume, Kit, Kits};
pub use persist::BagError;
pub use wear::{EquipError, Equipment, Worn};
