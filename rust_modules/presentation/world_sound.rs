//! The sounds of the world. `AnimationSounds` plays the sounds its actor's
//! animations call for: blows, hurt, death and footsteps. `WorldAttenuation`
//! makes every sound in space fade with its distance to the camera.

use godot::classes::audio_stream_player_3d::AttenuationModel;
use godot::classes::{
    AudioStreamPlayer, AudioStreamPlayer3D, CanvasItem, INode, Node, Node3D, PackedScene,
};
use godot::global::{godot_error, linear_to_db};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct AnimationSounds {
    /// The sound scene of each mark, an `AudioStreamPlayer3D` that plays itself.
    #[export]
    sounds: Array<Gd<PackedScene>>,
    base: Base<Node>,
}

#[godot_api]
impl AnimationSounds {
    /// Called by the animations' method tracks: the sound of `mark`, where the
    /// actor stands. It outlives the actor.
    #[func]
    fn mark(&self, mark: i64) {
        let Some(scene) = usize::try_from(mark)
            .ok()
            .and_then(|mark| self.sounds.get(mark))
        else {
            godot_error!("presentation: mark {mark} has no sound");
            return;
        };
        let Some(mut player) = scene
            .instantiate()
            .and_then(|made| made.try_cast::<AudioStreamPlayer3D>().ok())
        else {
            godot_error!("presentation: mark {mark} is not a sound in space");
            return;
        };
        let actor = self
            .base()
            .get_parent()
            .and_then(|parent| parent.try_cast::<Node3D>().ok());
        let tree = self.base().get_tree();
        let world = tree
            .get_current_scene()
            .or_else(|| Some(tree.get_root().upcast()));
        let (Some(actor), Some(mut world)) = (actor, world) else {
            player.free();
            return;
        };
        let done = player.callable("queue_free");
        player.connect("finished", &done);
        player.set_position(actor.get_global_position());
        world.add_child(&player);
    }
}

/// The music of one screen: its child `Music` plays from the start while the
/// screen named `screen` shows, and stops when it does not.
#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct MenuMusic {
    #[export]
    screen: StringName,
    shown: Option<Gd<CanvasItem>>,
    base: Base<Node>,
}

#[godot_api]
impl INode for MenuMusic {
    fn process(&mut self, _delta: f64) {
        if !self.shown.as_ref().is_some_and(|s| s.is_instance_valid()) {
            let name = GString::from(&self.screen);
            let root = self.base().get_tree().get_root();
            self.shown = root
                .find_child_ex(&name)
                .owned(false)
                .done()
                .and_then(|found| found.try_cast::<CanvasItem>().ok());
        }
        let showing = self.shown.as_ref().is_some_and(|s| s.is_visible_in_tree());
        let Some(mut music) = self.base().try_get_node_as::<AudioStreamPlayer>("Music") else {
            return;
        };
        if showing && !music.is_playing() {
            music.play();
        } else if !showing && music.is_playing() {
            music.stop();
        }
    }
}

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct WorldAttenuation {
    /// Within this distance of the camera a sound is at full volume.
    #[export]
    inner_radius: f32,
    /// Past `inner_radius`, the distance over which a sound fades to silence.
    #[export]
    falloff_distance: f32,
    heard: Vec<Gd<AudioStreamPlayer3D>>,
    base: Base<Node>,
}

#[godot_api]
impl INode for WorldAttenuation {
    fn ready(&mut self) {
        let hear = self.to_gd().callable("hear");
        self.base().get_tree().connect("node_added", &hear);
    }

    fn process(&mut self, _delta: f64) {
        self.fade();
    }
}

#[godot_api]
impl WorldAttenuation {
    #[func]
    fn hear(&mut self, node: Gd<Node>) {
        let Ok(mut player) = node.try_cast::<AudioStreamPlayer3D>() else {
            return;
        };
        player.set_attenuation_model(AttenuationModel::DISABLED);
        player.set_max_distance(0.0);
        player.set_attenuation_filter_cutoff_hz(20_500.0);
        self.heard.push(player);
        // Whoever added it places it before the frame ends.
        self.to_gd().callable("fade").call_deferred(&[]);
    }

    /// The linear fade of the original's attenuation, heard from the camera.
    #[func]
    fn fade(&mut self) {
        self.heard.retain(|player| player.is_instance_valid());
        let camera = self
            .base()
            .get_viewport()
            .and_then(|view| view.get_camera_3d());
        let Some(camera) = camera else {
            return;
        };
        let ear = camera.get_global_position();
        for player in &mut self.heard {
            if !player.is_inside_tree() {
                continue;
            }
            let past = player.get_global_position().distance_to(ear) - self.inner_radius;
            let gain = (1.0 - past.max(0.0) / self.falloff_distance).clamp(0.0001, 1.0);
            player.set_volume_db(linear_to_db(f64::from(gain)) as f32);
        }
    }
}
