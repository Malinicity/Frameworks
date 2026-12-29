//! A component passes its time on the frames it names: the drawn ones unless it
//! says physics. The node is the parent of both, so the engine runs it first in
//! every frame and it reads what the frames before left.

use super::{apply, check};
use gas_godot::AbilitySystemComponent;
use godot::classes::{INode, Node};
use godot::prelude::*;

/// Drawn frames watched.
const WATCHED: u32 = 20;

#[derive(GodotClass)]
#[class(init, base=Node)]
struct ProbeClocks {
    steps: u32,
    frames: u32,
    stepped: f64,
    drawn: f64,
    /// The frames in which a component did not hold what its clock left.
    wrong: [u32; 2],
    base: Base<Node>,
}

impl ProbeClocks {
    fn component(&self, path: &str) -> Gd<AbilitySystemComponent> {
        self.base().get_node_as::<AbilitySystemComponent>(path)
    }

    /// Whether the effect and the tag of the component have lost `passed`
    /// seconds, and what has no end or is not held says so.
    fn left(&self, path: &str, passed: f64) -> bool {
        let component = self.component(path);
        let asc = component.bind();
        let close = |left: f64, right: f64| (left - right).abs() < 1.0e-9;
        close(asc.effect_time_remaining("Hex".into()), 5.0 - passed)
            && close(asc.tag_time_remaining("Cooldown".into()), 8.0 - passed)
            && asc.effect_time_remaining("Endless".into()) == -1.0
            && asc.effect_time_remaining("Strike".into()) == 0.0
            && asc.tag_time_remaining("State.Stunned".into()) == 0.0
    }
}

#[godot_api]
impl INode for ProbeClocks {
    fn ready(&mut self) {
        for path in [
            "Stepped/AbilitySystemComponent",
            "Drawn/AbilitySystemComponent",
        ] {
            let component = self.component(path);
            for effect in ["Hex", "Cooling", "Endless"] {
                apply(&component, effect);
            }
        }
    }

    fn physics_process(&mut self, delta: f64) {
        let held = self.left("Stepped/AbilitySystemComponent", self.stepped);
        self.wrong[0] += u32::from(!held);
        self.steps += 1;
        self.stepped += delta;
    }

    fn process(&mut self, delta: f64) {
        let held = self.left("Drawn/AbilitySystemComponent", self.drawn);
        self.wrong[1] += u32::from(!held);
        self.frames += 1;
        self.drawn += delta;
        if self.frames < WATCHED {
            return;
        }
        // The two clocks have to differ for the checks to say anything.
        let mut held = check("the_clocks_differ", self.steps > self.frames);
        held &= check(
            "a_physics_component_advances_once_per_physics_frame",
            self.wrong[0] == 0,
        );
        held &= check(
            "a_component_advances_once_per_drawn_frame",
            self.wrong[1] == 0,
        );
        let mut tree = self.base().get_tree();
        tree.quit_ex().exit_code(i32::from(!held)).done();
        self.base_mut().set_process(false);
        self.base_mut().set_physics_process(false);
    }
}
