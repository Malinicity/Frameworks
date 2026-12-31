//! What a cue puts into the game while it plays, and where.

use super::args::CueArgs;
use super::effects::{CueAttenuation, CueEffectSet, CuePlacement, PlacementMode};
use super::hooks::Names;
use super::notify::CueNotify;
use crate::report::report;
use godot::classes::audio_stream_player_3d::AttenuationModel;
use godot::classes::{
    AudioServer, AudioStream, AudioStreamPlayer, AudioStreamPlayer3D, Node3D, PackedScene,
    SceneTreeTimer,
};
use godot::prelude::*;

/// The nodes a cue made, so it can take them away or let them go.
#[derive(Default)]
pub(super) struct Spawned(Vec<Gd<Node>>);

impl Spawned {
    pub(super) fn clear(&mut self) {
        for mut node in self.0.drain(..) {
            if node.is_instance_valid() {
                node.queue_free();
            }
        }
    }

    pub(super) fn held(&self) -> usize {
        self.0.len()
    }

    /// Hand the nodes held from `first` on over to the world beside the cue, to
    /// go after `seconds`.
    pub(super) fn release(&mut self, first: usize, cue: &Gd<Node>, seconds: f64, names: &Names) {
        let tree = cue.is_inside_tree().then(|| cue.get_tree());
        let first = first.min(self.0.len());
        for mut node in self.0.drain(first..) {
            if !node.is_instance_valid() {
                continue;
            }
            if node.get_parent().as_ref() == Some(cue) {
                let Some(beside) = cue.get_parent() else {
                    continue;
                };
                node.reparent(&beside);
            }
            let timer: Option<Gd<SceneTreeTimer>> =
                tree.clone().map(|mut tree| tree.create_timer(seconds));
            match timer {
                Some(mut timer) => {
                    timer.connect(
                        &names.timeout,
                        &Callable::from_object_method(&node, &names.queue_free),
                    );
                }
                None => node.queue_free(),
            }
        }
    }
}

fn target_3d(params: &Gd<CueArgs>) -> Option<Gd<Node3D>> {
    let target = params.bind().living_target()?;
    target.try_cast::<Node3D>().ok()
}

fn placement_of(set: &CueEffectSet) -> Option<(PlacementMode, Vector3, bool, bool)> {
    let placement: Gd<CuePlacement> = set.placement.clone()?;
    let held = placement.bind();
    Some((
        held.mode,
        held.offset,
        held.follow_rotation,
        held.scale_by_magnitude,
    ))
}

/// The bus `set` names for its sounds. A player takes a name no bus has for
/// `Master` without a word, so it is said here.
fn bus_of(set: &CueEffectSet) -> Option<StringName> {
    if set.sounds.is_empty() || set.bus.is_empty() {
        return None;
    }
    if AudioServer::singleton().get_bus_index(&set.bus) < 0 {
        report(&[
            "GAS_Core: no audio bus is named ",
            &set.bus.to_string(),
            ": the sounds of a cue play on Master.",
        ]);
    }
    Some(set.bus.clone())
}

/// The distance `set` limits its sounds in space to. A player keeps no limit of its
/// own, so none is given for 0.
fn reach_of(set: &CueEffectSet) -> Option<f32> {
    let reach = set.max_distance;
    if set.sounds.is_empty() || reach == 0.0 {
        return None;
    }
    if reach > 0.0 && reach.is_finite() {
        return Some(reach);
    }
    report(&[
        "GAS_Core: the max distance of a cue set is not a distance: its sounds carry \
         without a limit.",
    ]);
    None
}

/// The gain and pitch `set` gives its sounds. A player keeps its own for one that
/// is none.
fn tone_of(set: &CueEffectSet) -> (Option<f32>, Option<f32>) {
    if set.sounds.is_empty() {
        return (None, None);
    }
    let gain = Some(set.volume_db).filter(|gain| gain.is_finite());
    if gain.is_none() {
        report(&["GAS_Core: the volume of a cue set is not a gain: its sounds keep their own."]);
    }
    let pitch = Some(set.pitch_scale).filter(|pitch| *pitch > 0.0 && pitch.is_finite());
    if pitch.is_none() {
        report(&[
            "GAS_Core: the pitch scale of a cue set is not a pitch: its sounds keep their own.",
        ]);
    }
    (gain, pitch)
}

fn model_of(set: &CueEffectSet) -> AttenuationModel {
    match set.attenuation_model {
        CueAttenuation::InverseDistance => AttenuationModel::INVERSE_DISTANCE,
        CueAttenuation::InverseSquareDistance => AttenuationModel::INVERSE_SQUARE_DISTANCE,
        CueAttenuation::Logarithmic => AttenuationModel::LOGARITHMIC,
        CueAttenuation::Disabled => AttenuationModel::DISABLED,
    }
}

impl CueNotify {
    pub(super) fn play_set(&mut self, set: Option<Gd<CueEffectSet>>, params: &Gd<CueArgs>) {
        let Some(set) = set else {
            return;
        };
        let held = set.bind();
        if held.is_empty() {
            return;
        }
        let bus = bus_of(&held);
        let reach = reach_of(&held);
        let tone = tone_of(&held);
        for stream in held.sounds.iter_shared() {
            self.spawn_sound(stream, bus.as_ref(), reach, tone, &held, params);
        }
        for scene in held
            .particles
            .iter_shared()
            .chain(held.decals.iter_shared())
        {
            self.spawn_scene(&scene, &held, params);
        }
        let shake = self.hooks.names.camera_shake.clone();
        self.request(&shake, &held.camera_shake, params);
        let haptics = self.hooks.names.haptics.clone();
        self.request(&haptics, &held.haptics, params);
    }

    /// Ask whoever listens for `what` by `signal`; nobody listening costs nothing.
    fn request(&mut self, signal: &StringName, what: &StringName, params: &Gd<CueArgs>) {
        if !what.is_empty() && self.base().has_connections(signal) {
            let said = [what.to_variant(), params.to_variant()];
            self.base_mut().emit_signal(signal, &said);
        }
    }

    fn spawn_sound(
        &mut self,
        stream: Gd<AudioStream>,
        bus: Option<&StringName>,
        reach: Option<f32>,
        (gain, pitch): (Option<f32>, Option<f32>),
        set: &CueEffectSet,
        params: &Gd<CueArgs>,
    ) {
        if target_3d(params).is_none() {
            let mut flat = AudioStreamPlayer::new_alloc();
            flat.set_stream(&stream);
            if let Some(bus) = bus {
                flat.set_bus(bus);
            }
            if let Some(gain) = gain {
                flat.set_volume_db(gain);
            }
            if let Some(pitch) = pitch {
                flat.set_pitch_scale(pitch);
            }
            self.adopt(flat.clone().upcast(), set, params);
            flat.play();
            return;
        }
        let mut player = AudioStreamPlayer3D::new_alloc();
        player.set_stream(&stream);
        if let Some(bus) = bus {
            player.set_bus(bus);
        }
        if let Some(reach) = reach {
            player.set_max_distance(reach);
        }
        if let Some(gain) = gain {
            player.set_volume_db(gain);
        }
        if let Some(pitch) = pitch {
            player.set_pitch_scale(pitch);
        }
        player.set_attenuation_model(model_of(set));
        self.adopt(player.clone().upcast(), set, params);
        self.place(&player.clone().upcast(), set, params);
        player.play();
    }

    fn spawn_scene(&mut self, scene: &Gd<PackedScene>, set: &CueEffectSet, params: &Gd<CueArgs>) {
        let Some(made) = scene.instantiate() else {
            return;
        };
        self.adopt(made.clone(), set, params);
        self.place(&made, set, params);
    }

    /// Put it into the game: on the target, or beside it, or on the cue.
    fn adopt(&mut self, node: Gd<Node>, set: &CueEffectSet, params: &Gd<CueArgs>) {
        self.spawned.0.push(node.clone());
        let attached =
            placement_of(set).is_none_or(|(mode, ..)| mode == PlacementMode::AttachToTarget);
        let target = params.bind().living_target();
        let host = target.and_then(|target| {
            if attached {
                Some(target)
            } else {
                target.get_parent()
            }
        });
        let mut host = if let Some(host) = host {
            host
        } else {
            self.to_gd().upcast()
        };
        host.add_child(&node);
    }

    fn place(&self, node: &Gd<Node>, set: &CueEffectSet, params: &Gd<CueArgs>) {
        let Ok(mut moved) = node.clone().try_cast::<Node3D>() else {
            return;
        };
        let placement = placement_of(set);
        let (mode, offset, follow, scales) = if let Some(held) = placement {
            held
        } else {
            (PlacementMode::AtTargetOrigin, Vector3::ZERO, true, false)
        };
        let mut origin =
            target_3d(params).map_or(Vector3::ZERO, |target| target.get_global_position());
        let said = params.bind();
        if mode == PlacementMode::AtLocation && said.has_location {
            origin = said.location;
        }
        if mode != PlacementMode::AttachToTarget {
            moved.set_global_position(origin + offset);
        } else if follow {
            moved.set_position(offset);
        } else {
            moved.set_as_top_level(true);
            moved.set_global_position(origin + offset);
            moved.set_global_rotation(Vector3::ZERO);
        }
        if scales {
            moved.set_scale(Vector3::ONE * said.normalized_magnitude.max(0.0) as f32);
        }
    }
}
