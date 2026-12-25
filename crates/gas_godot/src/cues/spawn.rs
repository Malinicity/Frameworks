//! What a cue puts into the game while it plays, and where.

use super::args::CueArgs;
use super::effects::{CueEffectSet, CuePlacement, PlacementMode};
use super::notify::CueNotify;
use crate::freeing::telling;
use godot::classes::{
    AudioStream, AudioStreamPlayer, AudioStreamPlayer3D, Node3D, PackedScene, SceneTreeTimer,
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
    pub(super) fn release(&mut self, first: usize, cue: &Gd<Node>, seconds: f64) {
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
                        "timeout",
                        &Callable::from_object_method(&node, "queue_free"),
                    );
                }
                None => node.queue_free(),
            }
        }
    }
}

fn target_3d(params: &Gd<CueArgs>) -> Option<Gd<Node3D>> {
    let target = params.bind().target.clone()?;
    target
        .is_instance_valid()
        .then(|| target.try_cast::<Node3D>().ok())
        .flatten()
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

impl CueNotify {
    /// Hand over what the cue made from `first` on. Nothing of the node is lent
    /// out meanwhile: the engine tells it of each child that leaves.
    pub(super) fn hand_over(&mut self, first: usize) {
        let mut spawned = std::mem::take(&mut self.spawned);
        let seconds = self.destroy_delay;
        spawned.release(first, &self.base_mut(), seconds);
        spawned.0.append(&mut self.spawned.0);
        self.spawned = spawned;
    }

    pub(super) fn play_set(&mut self, set: Option<Gd<CueEffectSet>>, params: &Gd<CueArgs>) {
        let Some(set) = set else {
            return;
        };
        let held = set.bind();
        if held.is_empty() {
            return;
        }
        for stream in held.sounds.iter_shared() {
            self.spawn_sound(stream, &held, params);
        }
        for scene in held
            .particles
            .iter_shared()
            .chain(held.decals.iter_shared())
        {
            self.spawn_scene(&scene, &held, params);
        }
        let mut base = self.base_mut();
        telling(|| {
            if !held.camera_shake.is_empty() {
                let shake = held.camera_shake.to_variant();
                base.emit_signal("camera_shake_requested", &[shake, params.to_variant()]);
            }
            if !held.haptics.is_empty() {
                let haptics = held.haptics.to_variant();
                base.emit_signal("haptics_requested", &[haptics, params.to_variant()]);
            }
        });
    }

    fn spawn_sound(&mut self, stream: Gd<AudioStream>, set: &CueEffectSet, params: &Gd<CueArgs>) {
        if target_3d(params).is_none() {
            let mut flat = AudioStreamPlayer::new_alloc();
            flat.set_stream(&stream);
            self.adopt(flat.clone().upcast(), set, params);
            flat.play();
            return;
        }
        let mut player = AudioStreamPlayer3D::new_alloc();
        player.set_stream(&stream);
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
        let target = params
            .bind()
            .target
            .clone()
            .filter(|target| target.is_instance_valid());
        let host = target.and_then(|target| {
            if attached {
                Some(target)
            } else {
                target.get_parent()
            }
        });
        match host {
            Some(mut host) => host.add_child(&node),
            // The engine tells a node of its new child: nothing of it is lent out.
            None => self.base_mut().add_child(&node),
        }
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
