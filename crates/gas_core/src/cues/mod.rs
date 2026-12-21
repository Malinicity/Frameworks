//! What plays a cue: which handler answers a tag and what is playing now.
//! The playing itself is the host's.

mod catalog;
mod playbacks;

pub use catalog::{CueCatalog, CueFlags};
pub use playbacks::{CueKey, CuePlaybacks};
