//! Rings the generated bell and says what its emissions asked for.
use godot::classes::{ClassDb, INode, Node};
use godot::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

fn made() -> u64 {
    crate::native::heap::asked().0
}

/// The blocks asked for by 64 calls of `method`, after 8 that warm it.
fn calls(bell: &mut Gd<Node>, method: &StringName) -> u64 {
    for _ in 0..8 {
        bell.call(method, &[]);
    }
    let before = made();
    for _ in 0..64 {
        bell.call(method, &[]);
    }
    made() - before
}

fn say(parts: &[&str]) {
    godot::global::print(&[parts.join(" ").to_variant()]);
}

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct BellDriver {
    base: Base<Node>,
}

#[godot_api]
impl INode for BellDriver {
    fn ready(&mut self) {
        let bell = ClassDb::singleton().instantiate("Bell");
        let Ok(mut bell) = bell.try_to::<Gd<Node>>() else {
            return say(&["NO BELL"]);
        };
        self.base_mut().add_child(&bell);
        let other = ClassDb::singleton().instantiate("Bell");
        let Ok(other) = other.try_to::<Gd<Node>>() else {
            return say(&["NO BELL"]);
        };
        let (rang, doomed) = (StringName::from("rang"), other.clone());
        let free_it = Callable::from_fn("free_it", move |_| doomed.clone().free());
        bell.connect(&rang, &free_it);
        bell.call("tell", &[other.to_variant()]);
        bell.disconnect(&rang, &free_it);
        let (ring, hush) = (StringName::from("ring"), StringName::from("hush"));
        let silent = calls(&mut bell, &hush);
        let nobody = calls(&mut bell, &ring);
        say(&[
            "NOBODY",
            &(i128::from(nobody) - i128::from(silent)).to_string(),
        ]);
        let times = Rc::new(Cell::new(0_u64));
        let count = Rc::clone(&times);
        let receiver = Callable::from_fn("rang", move |_| count.set(count.get() + 1));
        bell.connect(&rang, &receiver);
        let heard = calls(&mut bell, &ring);
        let added = i128::from(heard) - i128::from(nobody);
        say(&["HEARD", &added.to_string(), &(times.get() - 8).to_string()]);
        bell.disconnect(&rang, &receiver);
        // A receiver may free the bell that tells it: the activation ends quietly.
        let doomed = bell.clone();
        let leave = Callable::from_fn("leave", move |_| doomed.clone().free());
        bell.connect(&rang, &leave);
        bell.call(&ring, &[]);
        say(&["FREED", &(!bell.is_instance_valid()).to_string()]);
    }
}
