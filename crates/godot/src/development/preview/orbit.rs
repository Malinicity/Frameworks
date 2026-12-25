//! Where the cameras of the construction preview stand, as the mouse moves them. Nothing here
//! touches the engine: the view gives the drags and puts the cameras where this says.

use godot::builtin::{Vector2, Vector3};

/// Radians for a pixel dragged.
const TURN: f32 = 0.008;
/// How far from level the camera goes, short of the poles.
const STEEPEST: f32 = 1.5;
/// The part of the distance a dragged pixel moves the point looked at.
const PAN: f32 = 0.0015;
/// What one notch of the wheel changes the distance or the zoom by.
const NOTCH: f32 = 1.15;
const NEAREST: f32 = 0.1;
const FARTHEST: f32 = 10_000.0;
const SMALLEST: f32 = 0.02;
const LARGEST: f32 = 64.0;

/// A camera that turns about the point it looks at.
#[derive(Clone, Copy, Debug)]
pub(super) struct Orbit {
    pub target: Vector3,
    yaw: f32,
    pitch: f32,
    distance: f32,
}

impl Orbit {
    pub(super) fn seeing(eye: Vector3, target: Vector3) -> Self {
        let from = eye - target;
        let distance = from.length().max(NEAREST);
        Self {
            target,
            yaw: from.x.atan2(from.z),
            pitch: (from.y / distance).clamp(-1.0, 1.0).asin(),
            distance,
        }
    }

    pub(super) fn eye(&self) -> Vector3 {
        let level = self.pitch.cos() * self.distance;
        self.target
            + Vector3::new(
                self.yaw.sin() * level,
                self.pitch.sin() * self.distance,
                self.yaw.cos() * level,
            )
    }

    /// Turn about the point for a drag of `drag` pixels.
    pub(super) fn turn(&mut self, drag: Vector2) {
        self.yaw -= drag.x * TURN;
        self.pitch = (self.pitch + drag.y * TURN).clamp(-STEEPEST, STEEPEST);
    }

    /// Move what is looked at with the pointer, across the view.
    pub(super) fn pan(&mut self, drag: Vector2) {
        let forward = (self.target - self.eye()).normalized_or_zero();
        let right = forward.cross(Vector3::UP).normalized_or_zero();
        let up = right.cross(forward);
        self.target += (up * drag.y - right * drag.x) * (self.distance * PAN);
    }

    /// Come nearer by `notches`, or go farther when they are negative.
    pub(super) fn zoom(&mut self, notches: f32) {
        self.distance = (self.distance / NOTCH.powf(notches)).clamp(NEAREST, FARTHEST);
    }
}

/// A flat camera: where it is and how much larger it shows.
#[derive(Clone, Copy, Debug)]
pub(super) struct Flat {
    pub position: Vector2,
    pub zoom: f32,
}

impl Flat {
    /// Move what is shown with the pointer.
    pub(super) fn pan(&mut self, drag: Vector2) {
        self.position -= drag / self.zoom;
    }

    /// Zoom by `notches` keeping what is under the pointer, which is `point` from where the
    /// position of the camera is on the screen.
    pub(super) fn zoom_at(&mut self, point: Vector2, notches: f32) {
        let zoom = (self.zoom * NOTCH.powf(notches)).clamp(SMALLEST, LARGEST);
        self.position += point / self.zoom - point / zoom;
        self.zoom = zoom;
    }
}

#[cfg(test)]
mod tests {
    use super::{Flat, Orbit};
    use godot::builtin::{Vector2, Vector3};

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1.0e-3
    }

    fn start() -> Orbit {
        Orbit::seeing(Vector3::new(4.0, 3.0, 6.0), Vector3::ZERO)
    }

    #[test]
    fn a_drag_turns_the_camera_about_what_it_looks_at() {
        let mut held = start();
        assert!((held.eye() - Vector3::new(4.0, 3.0, 6.0)).length() < 1.0e-3);
        let far = held.eye().length();
        held.turn(Vector2::new(100.0, 0.0));
        assert!(close(held.eye().length(), far));
        assert!(close(held.eye().y, 3.0));
        assert!(held.eye().x < 4.0, "dragging right turns the camera left");
        held.turn(Vector2::new(0.0, 10_000.0));
        assert!(held.eye().y > 3.0 && held.eye().y < far);
    }

    #[test]
    fn a_pan_moves_the_eye_and_the_point_alike_across_the_view() {
        let mut held = start();
        let looked = held.eye() - held.target;
        held.pan(Vector2::new(50.0, -20.0));
        assert!(held.target.length() > 0.0);
        assert!((held.eye() - held.target - looked).length() < 1.0e-3);
        assert!(close(held.target.dot(looked), 0.0));
        assert!(held.target.y < 0.0, "dragging up takes the point down");
    }

    #[test]
    fn the_wheel_comes_nearer_and_goes_back() {
        let mut held = start();
        let far = held.eye().length();
        held.zoom(1.0);
        assert!(held.eye().length() < far);
        held.zoom(-1.0);
        assert!(close(held.eye().length(), far));
    }

    #[test]
    fn a_flat_view_zooms_about_the_pointer() {
        let mut held = Flat {
            position: Vector2::new(10.0, 20.0),
            zoom: 1.0,
        };
        let point = Vector2::new(100.0, 40.0);
        let under = held.position + point / held.zoom;
        held.zoom_at(point, 3.0);
        assert!(held.zoom > 1.0);
        assert!((held.position + point / held.zoom - under).length() < 1.0e-3);
        let at = held.position;
        held.pan(Vector2::new(30.0, 0.0));
        assert!(close(held.position.x, at.x - 30.0 / held.zoom));
    }
}
