//! GAS_Core in Godot. A game links this into its library, builds its world and
//! definitions in code and installs them once with [`install`].

#![forbid(unsafe_code)]

mod animation;
mod audit;
mod component;
mod cues;
mod debug;
mod facade;
mod failure;
pub mod freeing;
mod host;
#[cfg(debug_assertions)]
mod inspect;
mod kept;
mod locator;
mod net;
mod relay;
mod report;
mod scene;
mod signals;
mod targeting;
mod tasks;
mod values;

pub use animation::{Claim, Surface};
pub use component::{AbilitySystemComponent, Brought, CompatibilityProfile, ProcessCallback};
pub use cues::{
    CueArgs, CueAttenuation, CueEffectSet, CueHandler, CueLibrary, CueNotify, CuePlacement,
    HOOKS_NODE, PlacementMode, TARGET_METHOD, bind_cue, bind_handler, declare_cues,
    event as cue_event, fire_cue, is_cue_active, pooled_count, preallocate_cues, stop_cues_at,
    unbind_cue,
};
pub use debug::{GasOverlay, commands as debug_commands, run as run_debug_command};
pub use facade::{GasSpec, ability_handle};
pub use failure::failure_tag;
pub use host::{
    InstallError, WorldUnavailable, component_of, install, library, row_of, shutdown, with_world,
    with_world_or_later,
};
#[cfg(debug_assertions)]
pub use inspect::{Inspection, inspect};
pub use locator::{actor, find_for_node, node_of};
pub use net::{
    Span as NetSpan, Way as NetWay, bind as bind_net, close as close_net, open as open_net,
    recent_traffic as recent_net_traffic, take_notices as take_net_notices, unbind as unbind_net,
    with_net,
};
pub use relay::Signal;
pub use scene::scene_ability;
pub use signals::Tell;
pub use targeting::{
    ALL_LAYERS, Aim, Aimer, Preset, Ray, Step, Sweep, TargetReticle2D, TargetReticle3D, overlap_2d,
    overlap_3d, raycast_2d, raycast_3d,
};
pub use tasks::{
    AnimationOutcome, AnimationShape, MoveTo, PlayAnimation, RootMotion, SpawnActor,
    VisualizeTargeting, WaitOverlap, WaitVelocityChange,
};
pub use values::{GasGrant, GasNotice, engine_stream};
