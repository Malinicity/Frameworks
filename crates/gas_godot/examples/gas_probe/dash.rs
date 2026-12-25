//! An ability written as a class of a scene.

use gas_core::world::{Ability, AbilityCx, Flow};
use gas_godot::component_of;
use godot::classes::Node;
use godot::prelude::*;
use std::cell::Cell;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct ProbeDash {
    base: Base<Node>,
    runs: Cell<u32>,
    frees: Cell<bool>,
}

impl ProbeDash {
    pub fn runs(&self) -> u32 {
        self.runs.get()
    }

    /// The next activation frees the body the ability runs on.
    pub fn free_body_next(&self) {
        self.frees.set(true);
    }
}

#[godot_dyn]
impl Ability for ProbeDash {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        self.runs.set(self.runs.get() + 1);
        let component = component_of(cx.entity()).filter(|_| self.frees.get());
        if let Some(body) = component.and_then(|component| component.get_parent()) {
            body.free();
        }
        Flow::Waiting
    }
}
