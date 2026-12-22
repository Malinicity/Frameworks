//! The two consumers of the delivery test: a game written by hand and a game that calls what a
//! document generated. Each says one line when it enters the tree.

use super::{call, say};
use godot::classes::{INode, Node};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(base = Node, init)]
struct DeliveryCode {
    base: Base<Node>,
}

#[godot_api]
impl INode for DeliveryCode {
    fn ready(&mut self) {
        say(&["CODE ".to_variant(), (40_i64 + 2).to_variant()]);
    }
}

#[derive(GodotClass)]
#[class(base = Node, init)]
struct DeliveryMixed {
    base: Base<Node>,
}

#[godot_api]
impl INode for DeliveryMixed {
    fn ready(&mut self) {
        let given = call(
            "Functions",
            "add",
            &[40_i64.to_variant(), 2_i64.to_variant()],
        );
        say(&["MIXED ".to_variant(), given]);
    }
}

/// The game of the iteration measurement: it reads what the library must answer from a file, and
/// says whether it did.
#[derive(GodotClass)]
#[class(base = Node, init)]
struct IterationProbe {
    base: Base<Node>,
}

#[godot_api]
impl INode for IterationProbe {
    fn ready(&mut self) {
        let expected = godot::classes::FileAccess::get_file_as_string("res://expected.txt")
            .to_string()
            .trim()
            .parse::<i64>()
            .map_or(0, |held| held);
        let got = call("Functions", "probe", &[]);
        let right = got == expected.to_variant();
        say(&[if right { "READY " } else { "WRONG " }.to_variant(), got]);
    }
}
