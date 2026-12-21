use super::avatar;
use gas_core::world::{CancelReason, Payload, Task, TaskCx, TaskStep};
use godot::classes::{AnimationTree, CharacterBody2D, CharacterBody3D, Node2D, Node3D};
use godot::prelude::*;
use std::cell::{Cell, RefCell};

fn position(node: &Gd<Node>) -> Option<Vector3> {
    if let Ok(body) = node.clone().try_cast::<Node3D>() {
        return Some(body.get_global_position());
    }
    let flat = node.clone().try_cast::<Node2D>().ok()?;
    let at = flat.get_global_position();
    Some(Vector3::new(at.x, at.y, 0.0))
}

fn place(node: &Gd<Node>, spot: Vector3) {
    if let Ok(mut body) = node.clone().try_cast::<Node3D>() {
        body.set_global_position(spot);
    } else if let Ok(mut flat) = node.clone().try_cast::<Node2D>() {
        flat.set_global_position(Vector2::new(spot.x, spot.y));
    }
}

/// Carry a body to a point over some seconds, in a straight line.
pub struct MoveTo {
    moved: Gd<Node>,
    destination: Vector3,
    seconds: f64,
    run: RefCell<(f64, Vector3)>,
}

impl MoveTo {
    pub fn to_3d(moved: Gd<Node3D>, destination: Vector3, seconds: f64) -> Self {
        Self::new(moved.upcast(), destination, seconds)
    }

    /// The point is on the plane of the flat world.
    pub fn to_2d(moved: Gd<Node2D>, destination: Vector2, seconds: f64) -> Self {
        let lifted = Vector3::new(destination.x, destination.y, 0.0);
        Self::new(moved.upcast(), lifted, seconds)
    }

    fn new(moved: Gd<Node>, destination: Vector3, seconds: f64) -> Self {
        Self {
            moved,
            destination,
            seconds,
            run: RefCell::new((0.0, Vector3::ZERO)),
        }
    }

    fn step(&self, through: f64) -> TaskStep {
        let started = self.run.borrow().1;
        place(&self.moved, started.lerp(self.destination, through as f32));
        if through >= 1.0 {
            TaskStep::Succeeded(Payload::None)
        } else {
            TaskStep::Pending
        }
    }
}

impl Task for MoveTo {
    fn start(&self, _cx: &mut TaskCx<'_>) -> TaskStep {
        let Some(from) = self
            .moved
            .is_instance_valid()
            .then(|| position(&self.moved))
            .flatten()
        else {
            return TaskStep::Cancelled(CancelReason::Aborted);
        };
        self.run.borrow_mut().1 = from;
        if self.seconds <= 0.0 {
            return self.step(1.0);
        }
        TaskStep::Pending
    }

    fn advance(&self, _cx: &mut TaskCx<'_>, delta: f64) -> TaskStep {
        if !self.moved.is_instance_valid() {
            return TaskStep::Cancelled(CancelReason::Aborted);
        }
        let through = {
            let mut run = self.run.borrow_mut();
            run.0 += delta;
            (run.0 / self.seconds).clamp(0.0, 1.0)
        };
        self.step(through)
    }
}

/// Reads the motion a tree's animation asks of its body, each frame. The body
/// is moved by whoever reads it: this only says what the animation wants.
pub struct RootMotion {
    tree: Gd<AnimationTree>,
    /// Zero keeps it until the ability ends.
    seconds: f64,
    elapsed: Cell<f64>,
    motion: Cell<Vector3>,
}

impl RootMotion {
    pub fn new(tree: Gd<AnimationTree>, seconds: f64) -> Self {
        Self {
            tree,
            seconds,
            elapsed: Cell::new(0.0),
            motion: Cell::new(Vector3::ZERO),
        }
    }

    /// The motion of the last frame.
    pub fn motion(&self) -> Vector3 {
        self.motion.get()
    }
}

impl Task for RootMotion {
    fn start(&self, _cx: &mut TaskCx<'_>) -> TaskStep {
        if self.tree.is_instance_valid() {
            TaskStep::Pending
        } else {
            TaskStep::Cancelled(CancelReason::Aborted)
        }
    }

    fn advance(&self, _cx: &mut TaskCx<'_>, delta: f64) -> TaskStep {
        if !self.tree.is_instance_valid() {
            return TaskStep::Cancelled(CancelReason::Aborted);
        }
        self.motion.set(self.tree.get_root_motion_position());
        self.elapsed.set(self.elapsed.get() + delta);
        if self.seconds > 0.0 && self.elapsed.get() >= self.seconds {
            self.motion.set(Vector3::ZERO);
            return TaskStep::Succeeded(Payload::None);
        }
        TaskStep::Pending
    }

    fn cancel(&self, _cx: &mut TaskCx<'_>) {
        self.motion.set(Vector3::ZERO);
    }
}

/// The velocity of a body that can say it.
fn velocity_of(body: &Gd<Node>) -> Vector3 {
    if let Ok(flat) = body.clone().try_cast::<CharacterBody2D>() {
        let said = flat.get_velocity();
        return Vector3::new(said.x, said.y, 0.0);
    }
    if let Ok(solid) = body.clone().try_cast::<CharacterBody3D>() {
        return solid.get_velocity();
    }
    let said = body.get("velocity");
    if let Ok(spatial) = said.try_to::<Vector3>() {
        return spatial;
    }
    said.try_to::<Vector2>()
        .map_or(Vector3::ZERO, |flat| Vector3::new(flat.x, flat.y, 0.0))
}

/// Wait until the avatar moves fast enough, along a direction when one is
/// given.
pub struct WaitVelocityChange {
    direction: Vector3,
    minimum: f32,
    reached: Cell<Vector3>,
}

impl WaitVelocityChange {
    pub fn new(direction: Vector3, minimum: f32) -> Self {
        Self {
            direction,
            minimum,
            reached: Cell::new(Vector3::ZERO),
        }
    }

    /// The velocity that ended the wait.
    pub fn reached(&self) -> Vector3 {
        self.reached.get()
    }

    fn counts(&self, moving: Vector3) -> bool {
        if self.direction.is_zero_approx() {
            moving.length() >= self.minimum
        } else {
            moving.dot(self.direction.normalized()) >= self.minimum
        }
    }
}

impl Task for WaitVelocityChange {
    fn start(&self, _cx: &mut TaskCx<'_>) -> TaskStep {
        TaskStep::Pending
    }

    fn advance(&self, cx: &mut TaskCx<'_>, _delta: f64) -> TaskStep {
        let moving = avatar(cx).map_or(Vector3::ZERO, |body| velocity_of(&body));
        if !self.counts(moving) {
            return TaskStep::Pending;
        }
        self.reached.set(moving);
        TaskStep::Succeeded(Payload::None)
    }
}
