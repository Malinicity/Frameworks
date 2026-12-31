//! Three bodies walk into a step: see `engine/step.rs`.

use crate::ops::{ask, new_node, real, text};
use crate::{Done, Scenario, fixed, say};
use godot::classes::{BoxShape3D, CapsuleShape3D, CollisionShape3D, Node, Node3D, StaticBody3D};
use godot::prelude::*;

struct Walk {
    /// Each body and the step height it is told.
    bodies: Vec<(Gd<Node3D>, f64)>,
    frames: u32,
}

fn box_at(host: &mut Gd<Node>, size: Vector3, at: Vector3) {
    let mut held = BoxShape3D::new_gd();
    held.set_size(size);
    let mut shape = CollisionShape3D::new_alloc();
    shape.set_shape(&held);
    let mut body = StaticBody3D::new_alloc();
    body.add_child(&shape);
    body.set_position(at);
    host.add_child(&body);
}

pub(super) fn steps(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    box_at(
        host,
        Vector3::new(30.0, 1.0, 30.0),
        Vector3::new(0.0, -0.5, 0.0),
    );
    let mut bodies = Vec::new();
    // The height of each step, and the step height its body is told.
    for (lane, (step, told)) in (0u8..).zip([(0.3, 0.4), (0.6, 0.4), (0.3, 0.0)]) {
        let z = f32::from(lane) * 4.0;
        box_at(
            host,
            Vector3::new(8.0, step, 2.0),
            Vector3::new(4.0, step / 2.0, z),
        );
        let climber = new_node("Climber").and_then(|node| node.try_cast::<Node3D>().ok());
        let Some(mut climber) = climber else {
            say(&[text("MISSING Climber")]);
            return Box::new(Done);
        };
        let mut held = CapsuleShape3D::new_gd();
        held.set_radius(0.4);
        held.set_height(1.8);
        let mut shape = CollisionShape3D::new_alloc();
        shape.set_shape(&held);
        climber.add_child(&shape);
        climber.set_position(Vector3::new(-1.5, 0.901, z));
        host.add_child(&climber);
        bodies.push((climber, told));
    }
    Box::new(Walk { bodies, frames: 0 })
}

impl Scenario for Walk {
    fn step(&mut self, _host: &mut Gd<Node>, _delta: f64) -> bool {
        false
    }

    fn physics(&mut self, _host: &mut Gd<Node>, _delta: f64) -> bool {
        if self.frames < 90 {
            self.frames += 1;
            for (body, told) in &self.bodies {
                let velocity = Vector3::new(3.0, -2.0, 0.0).to_variant();
                ask(body, "walk", &[velocity, real(*told)]);
            }
            return false;
        }
        let mut said = String::from("STEPS");
        for (body, _) in &self.bodies {
            let height = body.get_position().y;
            said.push(' ');
            said.push_str(&fixed(height, 1));
        }
        say(&[text(&said)]);
        true
    }
}
