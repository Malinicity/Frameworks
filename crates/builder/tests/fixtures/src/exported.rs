//! A root with values the Inspector shows, as a class of a game has: a number, a text, a node
//! of its own and a resource.

use godot::classes::{Node3D, Resource};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(base = Node3D, init)]
struct ExportedRoot {
    #[export]
    #[init(val = 10)]
    health: i64,
    #[export]
    title: GString,
    #[export]
    aim: Option<Gd<Node3D>>,
    #[export]
    shape: Option<Gd<Resource>>,
    base: Base<Node3D>,
}
