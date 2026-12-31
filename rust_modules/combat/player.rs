//! `PlayerControl`, the camera rig of the player scene: input to intents and
//! casts, and the camera that follows. Its parent is the player body.

use godot::classes::{
    Camera3D, CharacterBody3D, INode3D, Input, InputEvent, InputEventMouseMotion, Node3D,
    SpringArm3D,
};
use godot::global::godot_error;
use godot::prelude::*;

use super::actor::CombatActor;
use super::session::CombatSession;
use super::world;
use crate::modules::loadout;

#[derive(GodotClass)]
#[class(init, base=Node3D)]
pub struct PlayerControl {
    /// Metres the pick ray through the mouse reaches. The angle and the length
    /// of the camera are the ones of the `Arm` child.
    #[export]
    ray_length: f64,
    /// Radians the camera turns around the body per pixel dragged sideways
    /// with `camera_orbit` held. Pitch, distance and view angle stay.
    #[export]
    orbit_sensitivity: f64,
    /// A button held while a menu closed is not a new order.
    wait_release: bool,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for PlayerControl {
    fn ready(&mut self) {
        self.base_mut().set_as_top_level(true);
        if self.arm().is_none() {
            godot_error!("combat: the player rig has no SpringArm3D named Arm");
        }
        self.place();
    }

    /// The rig stands apart from the body, so turning it orbits the camera;
    /// walking reads the yaw of the arm and follows.
    fn input(&mut self, event: Gd<InputEvent>) {
        let Ok(motion) = event.try_cast::<InputEventMouseMotion>() else {
            return;
        };
        if Input::singleton().is_action_pressed("camera_orbit") {
            let turn = motion.get_relative().x * self.orbit_sensitivity as f32;
            self.base_mut().rotate_y(-turn);
        }
    }

    fn physics_process(&mut self, _delta: f64) {
        self.place();
        let Some(body) = self.body() else {
            return;
        };
        let Some(mut actor) = body.try_get_node_as::<CombatActor>("Combat") else {
            return;
        };
        if !actor.bind().alive() {
            return;
        }
        self.keys(&mut actor);
        self.slots(&body, &mut actor);
    }
}

impl PlayerControl {
    fn body(&self) -> Option<Gd<CharacterBody3D>> {
        self.base().get_parent()?.try_cast().ok()
    }

    fn arm(&self) -> Option<Gd<SpringArm3D>> {
        self.base().try_get_node_as::<SpringArm3D>("Arm")
    }

    /// The camera follows the body with no lag and no zoom; the arm places it.
    fn place(&mut self) {
        let Some(body) = self.body() else {
            return;
        };
        self.base_mut()
            .set_global_position(body.get_global_position());
    }

    /// WASD relative to the camera, the only way to walk.
    fn keys(&self, actor: &mut Gd<CombatActor>) {
        let input = Input::singleton();
        let axis = input.get_vector("move_left", "move_right", "move_forward", "move_back");
        if axis.length_squared() > 0.0 {
            let Some(arm) = self.arm() else {
                return;
            };
            let yaw = arm.get_global_rotation().y;
            let direction = Vector3::new(axis.x, 0.0, axis.y).rotated(Vector3::UP, yaw);
            actor.bind_mut().move_toward(direction);
        } else if ["move_left", "move_right", "move_forward", "move_back"]
            .iter()
            .any(|name| input.is_action_just_released(*name))
        {
            actor.bind_mut().move_toward(Vector3::ZERO);
        }
    }

    /// The enemy and the point of the level under the cursor. The floor is not
    /// flat: a pick against a plane lands behind the body on a lower floor.
    fn under_cursor(&self) -> (Option<Gd<CharacterBody3D>>, Option<Vector3>) {
        let Some(camera) = self.base().try_get_node_as::<Camera3D>("Arm/Camera") else {
            return (None, None);
        };
        let Some(viewport) = camera.get_viewport() else {
            return (None, None);
        };
        let mouse = viewport.get_mouse_position();
        let from = camera.project_ray_origin(mouse);
        let to = from + camera.project_ray_normal(mouse) * self.ray_length as f32;
        let Some(mut space) = camera.clone().upcast::<Node3D>().get_world_3d() else {
            return (None, None);
        };
        let point = |hit: &VarDictionary| hit.get("position")?.try_to::<Vector3>().ok();
        let enemy = world::ray(&mut space, from, to, world::layer("Enemy"))
            .and_then(|hit| hit.get("collider")?.try_to::<Gd<CharacterBody3D>>().ok());
        let ground = world::ray(&mut space, from, to, world::layer("World"));
        (enemy, ground.as_ref().and_then(point))
    }

    /// Where a cast goes: the level under the cursor and, where it has nothing,
    /// the point under the cursor level with the feet of the body.
    fn aim(&self, body: &Gd<CharacterBody3D>, ground: Option<Vector3>) -> Vector3 {
        let feet = body.get_global_position();
        if let Some(point) = ground {
            return point;
        }
        let Some(camera) = self.base().try_get_node_as::<Camera3D>("Arm/Camera") else {
            return feet;
        };
        let Some(viewport) = camera.get_viewport() else {
            return feet;
        };
        let mouse = viewport.get_mouse_position();
        let level = Plane::new(Vector3::UP, feet.y);
        if let Some(point) = level.intersect_ray(
            camera.project_ray_origin(mouse),
            camera.project_ray_normal(mouse),
        ) {
            return point;
        }
        feet
    }

    /// LMB, RMB and the keys 1 to 4 cast the spell of their slot, and again
    /// while held. LMB casts at the enemy under the cursor, or with the force
    /// key at the point under it, and otherwise does nothing: it never walks.
    /// The others cast toward the cursor.
    fn slots(&mut self, body: &Gd<CharacterBody3D>, actor: &mut Gd<CombatActor>) {
        let input = Input::singleton();
        if !loadout::ACTIVE
            .iter()
            .any(|(_, action)| input.is_action_pressed(*action))
        {
            self.wait_release = false;
            return;
        }
        if self.wait_release {
            return;
        }
        let Some(session) = session_of(body) else {
            return;
        };
        for (slot, (_, action)) in loadout::ACTIVE.iter().enumerate() {
            let primary = slot == loadout::PRIMARY;
            let button = primary || slot == loadout::SECONDARY;
            if !input.is_action_pressed(*action) || (button && over_interface(body)) {
                continue;
            }
            let held = session
                .bind()
                .run
                .as_ref()
                .and_then(|run| run.active_slot(slot).map(str::to_owned));
            let Some(spell) = held else {
                continue;
            };
            let (enemy, ground) = self.under_cursor();
            let force = primary && input.is_action_pressed("force_attack");
            let point = match &enemy {
                Some(target) if primary && !force => target.get_global_position(),
                None if primary && !force => continue,
                _ => self.aim(body, ground),
            };
            if input.is_action_just_pressed(*action) {
                let name = GString::from(spell.as_str());
                actor.bind_mut().cast(name, enemy, point, force);
            } else if actor.bind().ready_to_cast(&spell) {
                // A held action waits in silence: a refusal would be told on
                // every frame.
                drop(actor.bind_mut().request_cast(&spell, enemy, point, force));
            }
        }
    }
}

impl PlayerControl {
    /// The enemy under the cursor.
    pub fn target(&self) -> Option<Gd<CharacterBody3D>> {
        self.under_cursor().0
    }

    /// A held button counts again once released.
    pub fn require_release(&mut self) {
        self.wait_release = true;
    }
}

fn session_of(body: &Gd<CharacterBody3D>) -> Option<Gd<CombatSession>> {
    body.get_tree()
        .get_first_node_in_group("session")?
        .try_cast()
        .ok()
}

/// A click over the interface is not for the world.
fn over_interface(body: &Gd<CharacterBody3D>) -> bool {
    body.get_viewport()
        .and_then(|viewport| viewport.gui_get_hovered_control())
        .is_some()
}
