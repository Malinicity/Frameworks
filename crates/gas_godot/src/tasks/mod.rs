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

/// A node that was kept, if it has not been freed: a freed one cannot even be
/// cloned.
fn standing(held: &Option<Gd<Node>>) -> Option<Gd<Node>> {
    held.as_ref()
        .filter(|node| node.is_instance_valid())
        .cloned()
}

/// Where a task puts what it makes: `into`, or beside the avatar when none is
/// given. A node given and freed since is not replaced by another place.
fn place_for(into: Option<&Gd<Node>>, cx: &TaskCx<'_>) -> Option<Gd<Node>> {
    match into {
        Some(into) => into.is_instance_valid().then(|| into.clone()),
        None => avatar(cx).and_then(|body| body.get_parent()),
    }
}
