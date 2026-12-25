//! What plays animations, whether a player or a tree driving a state machine,
//! asked the same way.

use godot::classes::{
    AnimationMixer, AnimationNodeStateMachine, AnimationNodeStateMachinePlayback, AnimationPlayer,
    AnimationTree,
};
use godot::prelude::*;

const PLAYBACK: &str = "parameters/playback";

pub struct Surface {
    mixer: Gd<AnimationMixer>,
    /// The state machine of a tree, when it has one.
    machine: Option<Gd<AnimationNodeStateMachinePlayback>>,
}

impl Surface {
    /// None for a mixer that has been freed. One freed later is asked nothing.
    pub fn of(mixer: &Gd<AnimationMixer>) -> Option<Self> {
        // A freed node cannot even be cloned.
        if !mixer.is_instance_valid() {
            return None;
        }
        let machine = mixer
            .clone()
            .try_cast::<AnimationTree>()
            .ok()
            .and_then(|tree| {
                tree.get(PLAYBACK)
                    .try_to::<Gd<AnimationNodeStateMachinePlayback>>()
                    .ok()
            });
        Some(Self {
            mixer: mixer.clone(),
            machine,
        })
    }

    fn held(&self) -> Option<&Gd<AnimationMixer>> {
        Some(&self.mixer).filter(|mixer| mixer.is_instance_valid())
    }

    pub fn can_play(&self, animation: &StringName) -> bool {
        if !self.mixer.is_instance_valid() {
            return false;
        }
        if self.machine.is_some() {
            return self.machine_has(animation);
        }
        self.mixer.has_animation(animation)
    }

    pub fn play(&mut self, animation: &StringName) -> bool {
        if !self.can_play(animation) {
            return false;
        }
        if let Some(machine) = self.machine.as_mut() {
            machine.travel(animation);
            return true;
        }
        match self.mixer.clone().try_cast::<AnimationPlayer>() {
            Ok(mut player) => {
                player.play_ex().name(animation).done();
                true
            }
            Err(_) => false,
        }
    }

    /// Where the marker is in the animation, if both exist.
    pub fn marker_time(&self, animation: &StringName, marker: &StringName) -> Option<f64> {
        let held = self.held()?.get_animation(animation)?;
        held.has_marker(marker)
            .then(|| held.get_marker_time(marker))
    }

    pub fn length_of(&self, animation: &StringName) -> f64 {
        self.held()
            .and_then(|mixer| mixer.get_animation(animation))
            .map_or(0.0, |held| held.get_length())
    }

    /// Only a player has a rate and a position to set; a tree's state machine
    /// runs by its own.
    pub fn shape(&mut self, rate: f64, from: f64) {
        let held = self.held().cloned();
        if let Some(Ok(mut player)) = held.map(|mixer| mixer.try_cast::<AnimationPlayer>()) {
            player.set_speed_scale(rate as f32);
            if from > 0.0 {
                player.seek_ex(from).update(true).done();
            }
        }
    }

    pub fn halt(&mut self) {
        if !self.mixer.is_instance_valid() {
            return;
        }
        if let Some(machine) = self.machine.as_mut() {
            machine.stop();
        } else if let Ok(mut player) = self.mixer.clone().try_cast::<AnimationPlayer>() {
            player.stop();
        }
    }

    fn machine_has(&self, state: &StringName) -> bool {
        let Ok(tree) = self.mixer.clone().try_cast::<AnimationTree>() else {
            return false;
        };
        tree.get_tree_root()
            .and_then(|root| root.try_cast::<AnimationNodeStateMachine>().ok())
            .is_some_and(|machine| machine.has_node(state))
    }
}
