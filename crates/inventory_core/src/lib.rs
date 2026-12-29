//! Items, stacks, grids, weight and equipment, independent of any engine.
//!
//! Every operation either happens whole or leaves the inventory as it was, and
//! says why it refused with a typed reason.
#![forbid(unsafe_code)]

pub mod catalog;
pub mod error;
pub mod ids;
pub mod inventory;
mod record;
mod trade;

#[cfg(feature = "gas")]
pub mod equipment;

pub use catalog::{Catalog, CatalogBuilder, CatalogError, ItemPrototype, MAX_STATE, StateSchema};
pub use error::InventoryError;
pub use ids::{BagId, ItemId, ItemProtoId, Mass, SlotId, SlotSet};
pub use inventory::{Grid, Inventory, Item, Need, Offer, Placement, Rules};
pub use record::LoadError;
pub use snapshot::{MAX_NAME, NameError};
pub use trade::{MAX_TRADE_BAGS, MAX_TRADE_LINES, TradeError, TradeLine, trade};
