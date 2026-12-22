//! The node of the engine project that Run starts for a document with no game around it: one
//! instance of every node class the contract of the installed generation names, and the static
//! function called `start` of each generated class that has one.

use godot::classes::class_db::ApiType;
use godot::classes::{ClassDb, FileAccess, INode, Node};
use godot::prelude::*;
use godot::register::info::MethodFlags;

/// What the installation of a generation says its library offers to scenes.
const CONTRACT: &str = "res://frameworks_generated/state/contract";
const HEADER: &str = "frameworks-contract 1";

#[derive(GodotClass)]
#[class(init, base=Node)]
struct FrameworksSandbox {
    base: Base<Node>,
}

/// The classes `contract` names, in its order. `None` for any other text.
fn named(contract: &str) -> Option<Vec<&str>> {
    let mut lines = contract.lines();
    if lines.next() != Some(HEADER) {
        return None;
    }
    let classes = lines.filter(|line| line.split('\t').next() == Some("class"));
    classes.map(|line| line.split('\t').nth(3)).collect()
}

/// Call `start` of every class of the generated library that declares it as a static function
/// of no parameter: those classes say their faults with `fault_kind`.
fn start() {
    let mut db = ClassDb::singleton();
    let entry = StringName::from("start");
    for name in db.get_inheriters_from_class("RefCounted").as_slice() {
        let name = StringName::from(&name.to_string());
        let marked = db
            .class_has_method_ex(&name, "fault_kind")
            .no_inheritance(true)
            .done();
        let callable = db
            .class_get_method_list_ex(&name)
            .no_inheritance(true)
            .done()
            .iter_shared()
            .any(|method| {
                let flags = super::dict::number(&method, "flags");
                super::dict::text(&method, "name") == "start"
                    && flags & MethodFlags::STATIC.ord() as i64 != 0
                    && super::dict::list(&method, "args").is_empty()
            });
        if marked && callable {
            db.class_call_static(&name, &entry, &[]);
        }
    }
}

impl FrameworksSandbox {
    /// Add one instance of each node class of the contract, then start the entries.
    fn begin(&mut self) -> Result<(), String> {
        let contract = FileAccess::get_file_as_string(CONTRACT).to_string();
        let classes = named(&contract).ok_or("Sandbox: no contract of the installed library")?;
        let db = ClassDb::singleton();
        for held in classes {
            let name = StringName::from(held);
            if !db.class_exists(&name) || db.class_get_api_type(&name) != ApiType::EXTENSION {
                return Err(["Sandbox: the library has no ", held].concat());
            }
            if db.is_parent_class(&name, "Node") && db.can_instantiate(&name) {
                let made = db.instantiate(&name).try_to::<Gd<Node>>();
                let made = made.map_err(|_| ["Sandbox: cannot make ", held].concat())?;
                godot::global::print(&[["Sandbox runs ", held].concat().to_variant()]);
                self.base_mut().add_child(&made);
            }
        }
        start();
        Ok(())
    }
}

#[godot_api]
impl INode for FrameworksSandbox {
    fn ready(&mut self) {
        if let Err(why) = self.begin() {
            godot::global::printerr(&[why.to_variant()]);
            self.base().get_tree().quit_ex().exit_code(1).done();
        }
    }
}
