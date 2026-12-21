//! Tasks an ability runs that need the engine: moving a body, playing an
//! animation, waiting for a body to enter an area. The core drives them and
//! ends them with the ability.

mod animation;
mod motion;
mod spawn;
mod visualize;

pub use animation::{AnimationOutcome, AnimationShape, PlayAnimation};
pub use motion::{MoveTo, RootMotion, WaitVelocityChange};
pub use spawn::{SpawnActor, WaitOverlap};
pub use visualize::VisualizeTargeting;

use crate::node_of;
use gas_core::world::TaskCx;
use godot::prelude::*;

/// The body an ability acts through.
fn avatar(cx: &TaskCx<'_>) -> Option<Gd<Node>> {
    node_of(cx.world.effect_target(cx.entity()))
}
