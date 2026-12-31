//! `CameraShake`, a child of the camera: shakes its lens on the hits the
//! session reports, unless the options screen says not to. The camera itself
//! does not move.

use godot::classes::{BaseButton, Camera3D, INode, Node, Tween};
use godot::global::godot_error;
use godot::prelude::*;

use super::motion::shake_offset;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct CameraShake {
    /// Metres the view moves at the start of a shake.
    #[export]
    amplitude: f64,
    #[export]
    critical_scale: f64,
    /// Seconds a shake takes to die out.
    #[export]
    duration: f64,
    /// Swings a second.
    #[export]
    frequency: f64,
    #[init(val = true)]
    enabled: bool,
    strength: f64,
    running: Option<Gd<Tween>>,
    base: Base<Node>,
}

#[godot_api]
impl INode for CameraShake {
    fn ready(&mut self) {
        self.listen_to_hits();
        self.listen_to_options();
    }
}

#[godot_api]
impl CameraShake {
    #[func]
    fn on_hit(
        &mut self,
        _position: Vector3,
        amount: f64,
        critical: bool,
        _blocked: bool,
        heal: bool,
    ) {
        if !self.enabled || heal || amount <= 0.0 {
            return;
        }
        let scale = if critical { self.critical_scale } else { 1.0 };
        self.strength = self.amplitude * scale;
        self.stop();
        let step = self.base().callable("on_step");
        let duration = self.duration;
        let mut tween = self.base_mut().create_tween();
        tween.tween_method(&step, &duration.to_variant(), &0.0.to_variant(), duration);
        self.running = Some(tween);
    }

    /// The tween of a shake, with the seconds it still has to run.
    #[func]
    fn on_step(&mut self, left: f64) {
        let offset = shake_offset(self.strength, self.frequency, left, self.duration);
        self.offset(offset);
    }

    #[func]
    fn on_toggle(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.stop();
            self.offset((0.0, 0.0));
        }
    }
}

impl CameraShake {
    fn stop(&mut self) {
        if let Some(mut tween) = self.running.take() {
            tween.kill();
        }
    }

    fn offset(&mut self, (x, y): (f64, f64)) {
        let camera = self.base().get_parent();
        if let Some(mut camera) = camera.and_then(|node| node.try_cast::<Camera3D>().ok()) {
            camera.set_h_offset(x as f32);
            camera.set_v_offset(y as f32);
        }
    }

    fn listen_to_hits(&mut self) {
        let session = self.base().get_tree().get_first_node_in_group("session");
        let Some(mut session) = session else {
            godot_error!("presentation: no session to hear hits from");
            return;
        };
        let heard = self.base().callable("on_hit");
        session.connect("hit", &heard);
    }

    /// The options screen owns the setting. It is loaded before any player
    /// exists, so the current value is read from its switch.
    fn listen_to_options(&mut self) {
        let root = self.base().get_tree().get_root();
        let screens = root
            .find_children_ex("*")
            .type_("OptionsScreen")
            .owned(false)
            .done();
        let Some(mut options) = screens.get(0) else {
            godot_error!("presentation: no OptionsScreen, camera shake stays on");
            return;
        };
        let heard = self.base().callable("on_toggle");
        options.connect("camera_shake_changed", &heard);
        let switch = options
            .find_child_ex("Shake")
            .owned(false)
            .done()
            .and_then(|node| node.try_cast::<BaseButton>().ok());
        let Some(switch) = switch else {
            godot_error!("presentation: the options screen has no Shake switch");
            return;
        };
        self.enabled = switch.is_pressed();
    }
}
