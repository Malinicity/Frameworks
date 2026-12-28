//! The mark that shows where an aim falls. A game gives it a look by adding
//! children and listening to `redrawn`.

use crate::Tell;
use gas_core::signals::{Place, TargetData};
use godot::classes::{INode2D, INode3D, Node2D, Node3D};
use godot::prelude::*;

crate::signal_names! {
    struct Signals { redrawn }
}

#[derive(GodotClass)]
#[class(init, base=Node3D)]
pub struct TargetReticle3D {
    base: Base<Node3D>,
    #[var(set = set_valid)]
    #[init(val = true)]
    valid: bool,
    #[var(set = face_source)]
    faces_source: bool,
    #[var(set = set_radius)]
    radius: f32,
    signals_named: Signals,
}

#[godot_api]
impl TargetReticle3D {
    #[signal]
    pub fn redrawn();

    #[func]
    fn set_valid(&mut self, value: bool) {
        self.valid = value;
        self.redraw();
    }

    #[func]
    fn face_source(&mut self, value: bool) {
        self.faces_source = value;
        self.redraw();
    }

    #[func]
    fn set_radius(&mut self, value: f32) {
        self.radius = value;
        self.redraw();
    }
}

impl TargetReticle3D {
    fn redraw(&mut self) {
        self.tell(self.signals_named.redrawn.clone(), |_| []);
    }

    /// Move to the first place the aim holds in space.
    pub fn follow(&mut self, data: &TargetData) {
        let spot = data.hits().iter().find_map(|hit| match hit.place {
            Some(Place::Space { position, .. }) => {
                Some(Vector3::new(position[0], position[1], position[2]))
            }
            _ => None,
        });
        if let (Some(spot), true) = (spot, self.base().is_inside_tree()) {
            self.base_mut().set_global_position(spot);
        }
        self.redraw();
    }
}

#[godot_api]
impl INode3D for TargetReticle3D {}

#[derive(GodotClass)]
#[class(init, base=Node2D)]
pub struct TargetReticle2D {
    base: Base<Node2D>,
    #[var(set = set_valid)]
    #[init(val = true)]
    valid: bool,
    #[var(set = face_source)]
    faces_source: bool,
    #[var(set = set_radius)]
    radius: f32,
    signals_named: Signals,
}

#[godot_api]
impl TargetReticle2D {
    #[signal]
    pub fn redrawn();

    #[func]
    fn set_valid(&mut self, value: bool) {
        self.valid = value;
        self.redraw();
    }

    #[func]
    fn face_source(&mut self, value: bool) {
        self.faces_source = value;
        self.redraw();
    }

    #[func]
    fn set_radius(&mut self, value: f32) {
        self.radius = value;
        self.redraw();
    }
}

impl TargetReticle2D {
    fn redraw(&mut self) {
        self.tell(self.signals_named.redrawn.clone(), |_| []);
    }

    /// Move to the first place the aim holds on the plane.
    pub fn follow(&mut self, data: &TargetData) {
        let spot = data.hits().iter().find_map(|hit| match hit.place {
            Some(Place::Plane { position, .. }) => Some(Vector2::new(position[0], position[1])),
            _ => None,
        });
        if let (Some(spot), true) = (spot, self.base().is_inside_tree()) {
            self.base_mut().set_global_position(spot);
        }
        self.redraw();
    }
}

#[godot_api]
impl INode2D for TargetReticle2D {}
