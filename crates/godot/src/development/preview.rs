//! Shows what a class makes of itself, in a project of its own. What is shown is a copy made of
//! engine types only: nothing generated or scripted enters the tree. Argument after `--`: the
//! class.

use godot::classes::class_db::ApiType;
use godot::classes::node::ProcessMode;
use godot::classes::{
    Camera2D, Camera3D, ClassDb, DirectionalLight3D, INode, Material, MeshInstance3D, Node, Node2D,
    Node3D, Os, Resource,
};
use godot::prelude::*;

const DEEPEST: usize = 128;
const TRANSFORM_3D: [&str; 2] = ["transform", "visible"];
const TRANSFORM_2D: [&str; 5] = [
    "transform",
    "visible",
    "modulate",
    "self_modulate",
    "z_index",
];
const CONTROL: [&str; 9] = [
    "position",
    "size",
    "rotation",
    "scale",
    "pivot_offset",
    "visible",
    "modulate",
    "self_modulate",
    "z_index",
];

/// Native visual types with inert lifecycle; a different type is not silently replaced with an
/// empty node. Only the root may be a generated class.
fn properties(kind: &str) -> Option<Vec<&'static str>> {
    let more = |base: &[&'static str], extra: &[&'static str]| [base, extra].concat();
    Some(match kind {
        "Node" => Vec::new(),
        "Node2D" => TRANSFORM_2D.to_vec(),
        "Node3D" => TRANSFORM_3D.to_vec(),
        "Sprite2D" => more(
            &TRANSFORM_2D,
            &[
                "texture",
                "centered",
                "offset",
                "flip_h",
                "flip_v",
                "hframes",
                "vframes",
                "frame",
                "region_enabled",
                "region_rect",
            ],
        ),
        "MeshInstance3D" => more(
            &TRANSFORM_3D,
            &[
                "mesh",
                "material_override",
                "material_overlay",
                "cast_shadow",
            ],
        ),
        "Control" => CONTROL.to_vec(),
        "Label" => more(
            &CONTROL,
            &[
                "text",
                "horizontal_alignment",
                "vertical_alignment",
                "autowrap_mode",
            ],
        ),
        "ColorRect" => more(&CONTROL, &["color"]),
        _ => return None,
    })
}

/// Collision nodes draw nothing in a game: each is shown as the plain node that places what it
/// holds.
const BLIND: [(&str, &str); 6] = [
    ("CollisionObject2D", "Node2D"),
    ("CollisionShape2D", "Node2D"),
    ("CollisionPolygon2D", "Node2D"),
    ("CollisionObject3D", "Node3D"),
    ("CollisionShape3D", "Node3D"),
    ("CollisionPolygon3D", "Node3D"),
];

/// Whether the last call of the engine into the generated code gave up: the library classes
/// (`RefCounted` ones that have `fault_kind`) tell it.
fn last_fault() -> bool {
    let mut db = ClassDb::singleton();
    for name in db.get_inheriters_from_class("RefCounted").as_slice() {
        let name = StringName::from(&name.to_string());
        if db.class_get_api_type(&name) == ApiType::EXTENSION
            && db
                .class_has_method_ex(&name, "fault_kind")
                .no_inheritance(true)
                .done()
            && !db
                .class_call_static(&name, &StringName::from("fault_kind"), &[])
                .stringify()
                .is_empty()
        {
            return true;
        }
    }
    false
}

fn say(line: &str) {
    godot::global::print(&[line.to_variant()]);
}

fn core(class: &str) -> bool {
    ClassDb::singleton().class_get_api_type(&StringName::from(class)) == ApiType::CORE
}

fn display_type(node: &Gd<Node>, is_root: bool) -> String {
    let db = ClassDb::singleton();
    let mut kind = node.get_class().to_string();
    if is_root {
        while !kind.is_empty() && !core(&kind) {
            kind = db
                .get_parent_class(&StringName::from(kind.as_str()))
                .to_string();
        }
    }
    for (blind, shown) in BLIND {
        if db.is_parent_class(&StringName::from(kind.as_str()), &StringName::from(blind)) {
            return String::from(shown);
        }
    }
    kind
}

/// A resource that is not of the engine alone is not shown.
fn plain(value: &Variant) -> bool {
    match value.try_to::<Gd<Resource>>() {
        Ok(resource) => resource.get_script().is_none() && core(&resource.get_class().to_string()),
        Err(_) => true,
    }
}

/// Whether `node` or any under it is a `T`.
fn holds<T: Inherits<Node>>(node: &Gd<Node>) -> bool {
    node.clone().try_cast::<T>().is_ok()
        || node
            .get_children()
            .iter_shared()
            .any(|child| holds::<T>(&child))
}

fn display_only(node: &Gd<Node>, is_root: bool, depth: usize) -> Result<Gd<Node>, String> {
    let called = node.get_name().to_string();
    if depth > DEEPEST || node.get_script().is_some() {
        return Err([
            "Preview cannot display scripted or excessively nested node ",
            &called,
        ]
        .concat());
    }
    let kind = display_type(node, is_root);
    let Some(shown) = properties(&kind) else {
        return Err(["Preview cannot safely display ", &kind, " (", &called, ")"].concat());
    };
    let db = ClassDb::singleton();
    let made = db
        .instantiate(&StringName::from(kind.as_str()))
        .try_to::<Gd<Node>>()
        .map_err(|_| ["Preview cannot make ", &kind].concat())?;
    let mut copy = made;
    // One that was never in a tree may have no name.
    if !called.is_empty() {
        copy.set_name(&called);
    }
    copy.set_process_mode(ProcessMode::DISABLED);
    for property in shown {
        let value = node.get(property);
        if !plain(&value) {
            copy.free();
            return Err(["Preview cannot display a scripted resource: ", property].concat());
        }
        copy.set(property, &value);
    }
    if let Ok(mesh) = node.clone().try_cast::<MeshInstance3D>() {
        let mut target = copy.clone().cast::<MeshInstance3D>();
        for index in 0..mesh.get_surface_override_material_count() {
            let material: Option<Gd<Material>> = mesh.get_surface_override_material(index);
            let fine = material.as_ref().is_none_or(|held| {
                held.get_script().is_none() && core(&held.get_class().to_string())
            });
            if !fine {
                copy.free();
                return Err(String::from("Preview cannot display a scripted material"));
            }
            target.set_surface_override_material(index, material.as_ref());
        }
    }
    for child in node
        .get_children_ex()
        .include_internal(true)
        .done()
        .iter_shared()
    {
        let name = child.get_name().to_string();
        say(&[
            "  ".repeat(depth + 1),
            name.clone(),
            " (".to_owned(),
            child.get_class().to_string(),
            ")".to_owned(),
        ]
        .concat());
        match display_only(&child, false, depth + 1) {
            Ok(inner) => copy.add_child(&inner),
            Err(why) => {
                copy.free();
                return Err(why);
            }
        }
    }
    Ok(copy)
}

#[derive(GodotClass)]
#[class(init, base=Node)]
struct FrameworksPreview {
    base: Base<Node>,
}

#[godot_api]
impl INode for FrameworksPreview {
    fn ready(&mut self) {
        let arguments: Vec<String> = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .map(ToString::to_string)
            .collect();
        match self.show(&arguments) {
            Ok(()) => {}
            Err(why) => {
                godot::global::printerr(&[why.to_variant()]);
                self.base().get_tree().quit_ex().exit_code(1).done();
            }
        }
    }
}

impl FrameworksPreview {
    fn show(&mut self, arguments: &[String]) -> Result<(), String> {
        let [class] = arguments else {
            return Err(String::from("Preview needs exactly one class"));
        };
        let db = ClassDb::singleton();
        let named = StringName::from(class.as_str());
        if !db.can_instantiate(&named) {
            return Err([class, " has no instances to preview"].concat());
        }
        let held = db.instantiate(&named);
        let Ok(mut node) = held.try_to::<Gd<Node>>() else {
            // What counts its references goes with the value; anything else is freed here.
            if !db.is_parent_class(&named, "RefCounted")
                && let Ok(object) = held.try_to::<Gd<Object>>()
            {
                object.free();
            }
            return Err([class, " has no Construction"].concat());
        };
        if !node.has_method("Construction") {
            node.free();
            return Err([class, " has no Construction"].concat());
        }
        node.set_process_mode(ProcessMode::DISABLED);
        node.call("Construction", &[]);
        if !node.is_instance_valid() {
            return Err(String::from("Construction removed its instance"));
        }
        // A fault of the generated code returns as if nothing had happened: the class says the
        // last one of this call.
        let faulted = last_fault();
        if faulted {
            node.free();
            return Err(String::from("Construction did not finish: it faulted"));
        }
        say(&[
            "Construction of ",
            class,
            " made ",
            &node
                .get_child_count_ex()
                .include_internal(true)
                .done()
                .to_string(),
            " nodes",
        ]
        .concat());
        let shown = display_only(&node, true, 0);
        node.free();
        let display = shown?;
        let tree = self.base().get_tree();
        let mut root = tree.get_root();
        {
            root.set_title(&["Preview · ", class].concat());
            let mut scene = Node::new_alloc();
            scene.set_process_mode(ProcessMode::DISABLED);
            // The root is still setting up its children, so the scene hangs from this node.
            self.base_mut().add_child(&scene);
            scene.add_child(&display);
            // Each kind needs its own camera, wherever in the tree it is.
            if holds::<Node3D>(&display) {
                let mut camera = Camera3D::new_alloc();
                scene.add_child(&camera);
                camera.look_at_from_position(Vector3::new(4.0, 3.0, 6.0), Vector3::ZERO);
                camera.set_current(true);
                let mut sun = DirectionalLight3D::new_alloc();
                sun.set_rotation_degrees(Vector3::new(-50.0, -30.0, 0.0));
                scene.add_child(&sun);
            }
            if holds::<Node2D>(&display) {
                let mut camera = Camera2D::new_alloc();
                scene.add_child(&camera);
                camera.set_enabled(true);
            }
        }
        Ok(())
    }
}
