//! Choosing targets in a running engine: what the physics meets, where an
//! aim is taken from, the steps of a preset and the mark that shows an aim.

mod aim;
mod preset;
mod request;
mod reticle;
mod service;

pub use aim::{Aim, Aimer};
pub use preset::{Preset, Step};
pub use request::{ALL_LAYERS, Ray, Sweep};
pub use reticle::{TargetReticle2D, TargetReticle3D};
pub(crate) use service::accepts;
pub use service::{overlap_2d, overlap_3d, raycast_2d, raycast_3d};
