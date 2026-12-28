//! The copy that is shown, made of engine types only: each node of a class the preview knows,
//! with the properties that say how it looks and where it goes.

use super::super::dict;
use super::controls;
use super::refusal::Refusal;
use super::say;
use godot::classes::class_db::ApiType;
use godot::classes::node::ProcessMode;
use godot::classes::{ClassDb, Control, Material, MeshInstance3D, Node, Resource};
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
/// Where a control goes is its anchors and offsets, set in this order: a position or a size
/// would be read against a parent the copy does not have yet.
pub(super) const CONTROL: [&str; 25] = [
    "layout_direction",
    "custom_minimum_size",
    "clip_contents",
    "grow_horizontal",
    "grow_vertical",
    "anchor_left",
    "anchor_top",
    "anchor_right",
    "anchor_bottom",
    "offset_left",
    "offset_top",
    "offset_right",
    "offset_bottom",
    "size_flags_horizontal",
    "size_flags_vertical",
    "size_flags_stretch_ratio",
    "rotation",
    "scale",
    "pivot_offset",
    "visible",
    "modulate",
    "self_modulate",
    "z_index",
    "theme",
    "theme_type_variation",
];
const LABEL: [&str; 16] = [
    "text",
    "label_settings",
    "horizontal_alignment",
    "vertical_alignment",
    "autowrap_mode",
    "autowrap_trim_flags",
    "justification_flags",
    "paragraph_separator",
    "clip_text",
    "text_overrun_behavior",
    "uppercase",
    "lines_skipped",
    "max_lines_visible",
    "visible_characters",
    "text_direction",
    "language",
];
pub(super) const BUTTON: [&str; 16] = [
    "text",
    "icon",
    "flat",
    "disabled",
    "toggle_mode",
    "button_pressed",
    "alignment",
    "icon_alignment",
    "vertical_icon_alignment",
    "expand_icon",
    "clip_text",
    "text_overrun_behavior",
    "autowrap_mode",
    "autowrap_trim_flags",
    "text_direction",
    "language",
];
/// The limits go before the value they hold.
const PROGRESS: [&str; 12] = [
    "min_value",
    "max_value",
    "step",
    "page",
    "exp_edit",
    "rounded",
    "allow_greater",
    "allow_lesser",
    "value",
    "fill_mode",
    "show_percentage",
    "indeterminate",
];

/// Native visual types with inert lifecycle; a different type is not silently replaced with an
/// empty node. A node of a generated class is shown as the engine class it extends.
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
        "Control" | "Panel" | "MarginContainer" => CONTROL.to_vec(),
        "HBoxContainer" | "VBoxContainer" => more(&CONTROL, &["alignment"]),
        "Label" => more(&CONTROL, &LABEL),
        "Button" => more(&CONTROL, &BUTTON),
        "TextureRect" => more(
            &CONTROL,
            &["texture", "expand_mode", "stretch_mode", "flip_h", "flip_v"],
        ),
        "ProgressBar" => more(&CONTROL, &PROGRESS),
        "ColorRect" => more(&CONTROL, &["color"]),
        _ => return controls::properties(kind),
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

fn core(class: &str) -> bool {
    ClassDb::singleton().class_get_api_type(&StringName::from(class)) == ApiType::CORE
}

fn display_type(node: &Gd<Node>) -> String {
    let db = ClassDb::singleton();
    let mut kind = node.get_class().to_string();
    // A node of a generated class is shown as the engine class it extends, with what it
    // holds. Only engine types are made: no code of the project runs in the copy.
    while !kind.is_empty() && !core(&kind) {
        kind = db
            .get_parent_class(&StringName::from(kind.as_str()))
            .to_string();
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

fn scripted_resource(property: &str) -> Refusal {
    Refusal::Scripted(["resource: ", property].concat())
}

/// What a control was given over its theme: constants, colors, fonts and the like.
fn overrides(from: &Gd<Node>, to: &mut Gd<Node>) -> Result<(), Refusal> {
    if from.clone().try_cast::<Control>().is_err() {
        return Ok(());
    }
    for item in from.get_property_list().iter_shared() {
        let name = dict::text(&item, "name");
        if !name.starts_with("theme_override_") {
            continue;
        }
        let property = StringName::from(name.as_str());
        let value = from.get(&property);
        if value.is_nil() {
            continue;
        }
        if !plain(&value) {
            return Err(scripted_resource(&name));
        }
        to.set(&property, &value);
    }
    Ok(())
}

/// Give `copy` what `node` holds, and a copy of each node under it.
fn fill(
    node: &Gd<Node>,
    copy: &mut Gd<Node>,
    (shown, left_out): (&[&str], bool),
    depth: usize,
    left: &mut Option<Vec<String>>,
) -> Result<(), Refusal> {
    for property in shown {
        let value = node.get(*property);
        if !plain(&value) {
            return Err(scripted_resource(property));
        }
        copy.set(*property, &value);
    }
    overrides(node, copy)?;
    if let Ok(mesh) = node.clone().try_cast::<MeshInstance3D>()
        && let Ok(mut target) = copy.clone().try_cast::<MeshInstance3D>()
    {
        for index in 0..mesh.get_surface_override_material_count() {
            let material: Option<Gd<Material>> = mesh.get_surface_override_material(index);
            let fine = material.as_ref().is_none_or(|held| {
                held.get_script().is_none() && core(&held.get_class().to_string())
            });
            if !fine {
                return Err(Refusal::Scripted(String::from("material")));
            }
            target.set_surface_override_material(index, material.as_ref());
        }
    }
    // What is inside a node that is left out is its own.
    for child in node
        .get_children_ex()
        .include_internal(!left_out && !controls::composed(copy))
        .done()
        .iter_shared()
    {
        let name = child.get_name().to_string();
        say(&[
            "  ".repeat(depth + 1),
            name,
            " (".to_owned(),
            child.get_class().to_string(),
            ")".to_owned(),
        ]
        .concat());
        let inner = display_only(&child, depth + 1, left)?;
        copy.add_child(&inner);
    }
    controls::parts(node, copy);
    // A class replaced by another loses the room it asks for on its own.
    if left_out
        && let Ok(source) = node.clone().try_cast::<Control>()
        && let Ok(mut target) = copy.clone().try_cast::<Control>()
    {
        target.set_custom_minimum_size(source.get_combined_minimum_size());
    }
    Ok(())
}

/// What places the children of a node the preview does not copy.
fn placing(kind: &str) -> &'static str {
    let db = ClassDb::singleton();
    let kind = StringName::from(kind);
    for base in ["Control", "Node2D", "Node3D"] {
        if db.is_parent_class(&kind, &StringName::from(base)) {
            return base;
        }
    }
    "Node"
}

/// How the list of what is left out names a node: a name the engine made up says nothing.
fn told(name: &str, kind: &str) -> String {
    if name.is_empty() || name.starts_with('@') {
        String::from(kind)
    } else {
        [name, " (", kind, ")"].concat()
    }
}

/// The copy of `node` and of what is under it. A node of a class the preview does not copy is
/// refused; with `left` it is named there instead, and only places what it holds.
pub(super) fn display_only(
    node: &Gd<Node>,
    depth: usize,
    left: &mut Option<Vec<String>>,
) -> Result<Gd<Node>, Refusal> {
    let called = node.get_name().to_string();
    if node.get_script().is_some() {
        return Err(Refusal::Scripted(["node ", &called].concat()));
    }
    if depth > DEEPEST {
        return Err(Refusal::TooDeep(called));
    }
    let mut kind = display_type(node);
    let (shown, left_out) = match properties(&kind) {
        Some(shown) => (shown, false),
        None => {
            let Some(named) = left.as_mut() else {
                return Err(Refusal::Unsupported { kind, node: called });
            };
            named.push(told(&called, &kind));
            kind = String::from(placing(&kind));
            let Some(placed) = properties(&kind) else {
                return Err(Refusal::Unmade(kind));
            };
            (placed, true)
        }
    };
    let db = ClassDb::singleton();
    let mut copy = db
        .instantiate(&StringName::from(kind.as_str()))
        .try_to::<Gd<Node>>()
        .map_err(|_| Refusal::Unmade(kind))?;
    // One that was never in a tree may have no name.
    if !called.is_empty() {
        copy.set_name(&called);
    }
    copy.set_process_mode(ProcessMode::DISABLED);
    match fill(node, &mut copy, (&shown, left_out), depth, left) {
        Ok(()) => Ok(copy),
        Err(why) => {
            copy.free();
            Err(why)
        }
    }
}
