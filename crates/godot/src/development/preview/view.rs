//! The cameras of the construction preview and what the mouse does with them: a drag of the
//! left button turns the 3D camera about the scene, the middle or right button pans, and the
//! wheel zooms. A scene with no 3D pans with the left button too.

use super::orbit::{Flat, Orbit};
use godot::classes::camera_2d::AnchorMode;
use godot::classes::{
    Camera2D, Camera3D, CanvasLayer, Control, DirectionalLight3D, InputEvent,
    InputEventMouseButton, InputEventMouseMotion, Label, Node, Node2D, Node3D,
};
use godot::global::{MouseButton, MouseButtonMask};
use godot::prelude::*;

/// Whether `node` or any under it is a `T`.
fn holds<T: Inherits<Node>>(node: &Gd<Node>) -> bool {
    node.clone().try_cast::<T>().is_ok()
        || node
            .get_children()
            .iter_shared()
            .any(|child| holds::<T>(&child))
}

pub(super) struct View {
    solid: Option<(Gd<Camera3D>, Orbit)>,
    flat: Option<(Gd<Camera2D>, Flat)>,
}

fn solid(scene: &mut Gd<Node>) -> (Gd<Camera3D>, Orbit) {
    let camera = Camera3D::new_alloc();
    scene.add_child(&camera);
    let orbit = Orbit::seeing(Vector3::new(4.0, 3.0, 6.0), Vector3::ZERO);
    let mut held = (camera, orbit);
    place(&mut held);
    held.0.set_current(true);
    let mut sun = DirectionalLight3D::new_alloc();
    sun.set_rotation_degrees(Vector3::new(-50.0, -30.0, 0.0));
    scene.add_child(&sun);
    held
}

fn place((camera, orbit): &mut (Gd<Camera3D>, Orbit)) {
    camera.look_at_from_position(orbit.eye(), orbit.target);
}

/// What is of 2D is seen around the origin in the middle; controls alone stay anchored in the
/// window, so their camera starts at its corner.
fn flat(scene: &mut Gd<Node>, anchor: AnchorMode) -> (Gd<Camera2D>, Flat) {
    let mut camera = Camera2D::new_alloc();
    camera.set_anchor_mode(anchor);
    scene.add_child(&camera);
    camera.set_enabled(true);
    let held = Flat {
        position: Vector2::ZERO,
        zoom: 1.0,
    };
    (camera, held)
}

impl View {
    /// Give `scene`, which holds `display`, the cameras its kinds need.
    pub(super) fn of(scene: &mut Gd<Node>, display: &Gd<Node>) -> Self {
        // Each kind needs its own camera, wherever in the tree it is.
        let deep = holds::<Node3D>(display).then(|| solid(scene));
        let anchor = if holds::<Node2D>(display) {
            Some(AnchorMode::DRAG_CENTER)
        } else {
            holds::<Control>(display).then_some(AnchorMode::FIXED_TOP_LEFT)
        };
        Self {
            solid: deep,
            flat: anchor.map(|anchor| flat(scene, anchor)),
        }
    }

    pub(super) fn input(&mut self, event: &Gd<InputEvent>) {
        if let Ok(motion) = event.clone().try_cast::<InputEventMouseMotion>() {
            self.dragged(motion.get_button_mask(), motion.get_relative());
        } else if let Ok(button) = event.clone().try_cast::<InputEventMouseButton>()
            && button.is_pressed()
        {
            let notches = match button.get_button_index() {
                MouseButton::WHEEL_UP => 1.0,
                MouseButton::WHEEL_DOWN => -1.0,
                _ => return,
            };
            self.wheeled(button.get_position(), notches);
        }
    }

    fn dragged(&mut self, mask: MouseButtonMask, by: Vector2) {
        let left = mask.is_set(MouseButtonMask::LEFT);
        let pans = mask.is_set(MouseButtonMask::MIDDLE) || mask.is_set(MouseButtonMask::RIGHT);
        if !left && !pans {
            return;
        }
        if let Some(held) = self.solid.as_mut() {
            if pans {
                held.1.pan(by);
            } else {
                held.1.turn(by);
            }
            place(held);
        }
        // Turning is of the 3D camera alone.
        if (pans || self.solid.is_none())
            && let Some((camera, held)) = self.flat.as_mut()
        {
            held.pan(by);
            camera.set_position(held.position);
        }
    }

    fn wheeled(&mut self, at: Vector2, notches: f32) {
        if let Some(held) = self.solid.as_mut() {
            held.1.zoom(notches);
            place(held);
        }
        if let Some((camera, held)) = self.flat.as_mut() {
            let point = if camera.get_anchor_mode() == AnchorMode::DRAG_CENTER {
                at - camera.get_viewport_rect().size / 2.0
            } else {
                at
            };
            held.zoom_at(point, notches);
            camera.set_position(held.position);
            camera.set_zoom(Vector2::new(held.zoom, held.zoom));
        }
    }
}

/// Say over the scene what the preview does not show of it.
pub(super) fn note(line: &str) -> Gd<CanvasLayer> {
    let mut layer = CanvasLayer::new_alloc();
    let mut label = Label::new_alloc();
    label.set_text(line);
    label.set_position(Vector2::new(8.0, 8.0));
    layer.add_child(&label);
    layer
}
