//! An ability written as a class of a scene.

use gas_core::world::{Ability, AbilityCx, Flow};
use godot::classes::Node;
use godot::prelude::*;
use std::cell::Cell;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct ProbeDash {
    base: Base<Node>,
    runs: Cell<u32>,
}

impl ProbeDash {
    pub fn runs(&self) -> u32 {
        self.runs.get()
    }
}

#[godot_dyn]
impl Ability for ProbeDash {
    fn activate(&self, _cx: &mut AbilityCx<'_>) -> Flow {
        self.runs.set(self.runs.get() + 1);
        Flow::Waiting
    }
}
