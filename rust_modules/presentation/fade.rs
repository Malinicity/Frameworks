//! `CameraFade`, the box of BP_AuraCharacter and the fade of BP_FadeActor in
//! one area. The node rides on the current camera and its child shape, authored
//! in the camera's space, says what counts as in the way of the player. A mesh
//! of `meshes` fades while the box touches the solid volume it holds as a child
//! area and returns once it does not, as BI_FadeInterface does. The volume is
//! solid, so a camera inside a wall counts, which a triangle mesh would miss.

use godot::classes::{Area3D, IArea3D, MeshInstance3D};
use godot::global::move_toward;
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Area3D)]
pub struct CameraFade {
    /// The meshes that fade, each the parent of its volume.
    #[export]
    meshes: Array<NodePath>,
    /// Seconds of a whole fade, out or back.
    #[export]
    seconds: f64,
    /// `GeometryInstance3D.transparency` of a faded mesh: 1 is unseen.
    #[export]
    faded: f64,
    base: Base<Area3D>,
}

#[godot_api]
impl IArea3D for CameraFade {
    fn physics_process(&mut self, delta: f64) {
        let camera = self.base().get_viewport().and_then(|v| v.get_camera_3d());
        let Some(camera) = camera else {
            return;
        };
        self.base_mut()
            .set_global_transform(camera.get_global_transform());
        let hiding: Vec<Gd<Node>> = self
            .base()
            .get_overlapping_areas()
            .iter_shared()
            .filter_map(|volume| volume.get_parent())
            .collect();
        let step = self.faded / self.seconds * delta;
        for path in self.meshes.iter_shared() {
            let Some(mut mesh) = self.base().try_get_node_as::<MeshInstance3D>(&path) else {
                continue;
            };
            let hides = hiding.contains(&mesh.clone().upcast::<Node>());
            let target = if hides { self.faded } else { 0.0 };
            let now = move_toward(f64::from(mesh.get_transparency()), target, step);
            mesh.set_transparency(now as f32);
        }
    }
}
