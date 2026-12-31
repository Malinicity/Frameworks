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

/// How a sound in space fades with distance: the values of
/// `AudioStreamPlayer3D.attenuation_model`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, GodotConvert, Var, Export)]
#[godot(via = i64)]
pub enum CueAttenuation {
    #[default]
    InverseDistance,
    InverseSquareDistance,
    Logarithmic,
    Disabled,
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
    /// The audio bus `sounds` play on; empty leaves them on `Master`.
    #[export]
    pub bus: StringName,
    /// The gain of `sounds`, as `AudioStreamPlayer.volume_db`.
    #[export(range = (-80.0, 24.0, 0.01, suffix = "dB"))]
    pub volume_db: f32,
    /// The pitch and speed of `sounds`, as `AudioStreamPlayer.pitch_scale`.
    #[export(range = (0.01, 4.0, 0.01, or_greater))]
    #[init(val = 1.0)]
    pub pitch_scale: f32,
    /// How `sounds` fade with distance from a 3D target.
    #[export]
    pub attenuation_model: CueAttenuation,
    /// How far `sounds` carry from a 3D target, as `AudioStreamPlayer3D.max_distance`;
    /// 0 sets no limit.
    #[export(range = (0.0, 4096.0, 0.01, or_greater, suffix = "m"))]
    pub max_distance: f32,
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
