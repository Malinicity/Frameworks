//! The node of the engine project that Run starts for a document with no game around it: one
//! instance of every node class the compiled library registers, and the function called
//! `start` of each class that has one.

use super::OURS;
use godot::classes::class_db::ApiType;
use godot::classes::{ClassDb, INode, Node};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
struct FrameworksSandbox {
    base: Base<Node>,
}

#[godot_api]
impl INode for FrameworksSandbox {
    fn ready(&mut self) {
        let mut db = ClassDb::singleton();
        for name in db.get_inheriters_from_class("Node").as_slice() {
            let own = OURS.contains(&name.to_string().as_str());
            let name = StringName::from(&name.to_string());
            if !own
                && db.class_get_api_type(&name) == ApiType::EXTENSION
                && db.can_instantiate(&name)
                && let Some(made) = db.instantiate(&name).try_to::<Gd<Node>>().ok()
            {
                self.base_mut().add_child(&made);
            }
        }
        for name in db.get_inheriters_from_class("RefCounted").as_slice() {
            let name = StringName::from(&name.to_string());
            let with = |method: &str| {
                db.class_has_method_ex(&name, method)
                    .no_inheritance(true)
                    .done()
            };
            if with("fault_kind") && with("start") {
                db.class_call_static(&name, &StringName::from("start"), &[]);
            }
        }
    }
}
