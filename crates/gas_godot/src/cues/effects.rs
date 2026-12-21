//! What a cue plays: sounds, particles, decals, a camera shake, haptics. A
//! game makes these in the editor like any resource.

use godot::classes::{AudioStream, PackedScene};
use godot::prelude::*;

/// Where what a cue spawns goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, GodotConvert, Var, Export)]
#[godot(via = i64)]
pub enum PlacementMode {
    /// A child of the target, which carries it along.
    AttachToTarget,
    /// Beside the target, at the place the cue was told.
    AtLocation,
    /// Beside the target, at its origin.
    #[default]
    AtTargetOrigin,
}

#[derive(GodotClass)]
#[class(init, base=Resource)]
pub struct CuePlacement {
    base: Base<Resource>,
    #[export]
    pub mode: PlacementMode,
    #[export]
    pub offset: Vector3,
    #[export]
    #[init(val = true)]
    pub follow_rotation: bool,
    #[export]
    pub scale_by_magnitude: bool,
}

#[derive(GodotClass)]
#[class(init, base=Resource)]
pub struct CueEffectSet {
    base: Base<Resource>,
    #[export]
    pub sounds: Array<Gd<AudioStream>>,
    #[export]
    pub particles: Array<Gd<PackedScene>>,
    #[export]
    pub decals: Array<Gd<PackedScene>>,
    #[export]
    pub camera_shake: StringName,
    #[export]
    pub haptics: StringName,
    #[export]
    pub placement: Option<Gd<CuePlacement>>,
}

impl CueEffectSet {
    pub fn is_empty(&self) -> bool {
        self.sounds.is_empty()
            && self.particles.is_empty()
            && self.decals.is_empty()
            && self.camera_shake.is_empty()
            && self.haptics.is_empty()
    }
}
