//! What travels with a gameplay event and with a cue.

mod context;
mod cue;
mod event;
mod target;

pub use context::{Actor, EffectContext};
pub use cue::CueParams;
pub use event::{EventData, Origin};
pub use target::{Place, TargetData, TargetHit};
