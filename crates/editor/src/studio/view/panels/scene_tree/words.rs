//! The hierarchy and the staged edits in words.

use crate::studio::resource_tools::compose::{Node, Origin};
use builder::{PropertyValue, SceneEdit};

/// A node in the outline, marked when it is an instance or comes from one.
pub(super) fn node_label(node: &Node) -> String {
    let root = node.parent.is_none();
    let name = if root { "Scene root" } else { &node.name };
    let class = if node.class.is_empty() {
        String::new()
    } else {
        ["  · ", &node.class].concat()
    };
    let mark = match &node.origin {
        Origin::Here => String::new(),
        Origin::Instance(scene) if root => ["  · inherits ", scene].concat(),
        Origin::Instance(scene) => ["  · instance of ", scene].concat(),
        Origin::Within => String::from("  · from an instanced scene"),
        Origin::Inherited(scene) => ["  · inherited from ", scene].concat(),
    };
    [name, &class, &mark].concat()
}

/// A node by its place, in words.
fn named(node: &str) -> &str {
    if node == "." { "the scene root" } else { node }
}

/// Numbers as they are typed, without the noise of a change of unit.
fn listed(numbers: &[f64]) -> String {
    let numbers = numbers.iter();
    let numbers = numbers.map(|held| ((held * 10_000.0).round() / 10_000.0).to_string());
    numbers.collect::<Vec<_>>().join(", ")
}

fn degrees(radians: &[f64]) -> String {
    let held: Vec<f64> = radians.iter().map(|held| held.to_degrees()).collect();
    [&listed(&held), "°"].concat()
}

/// What an edit does.
pub(super) fn described(edit: &SceneEdit) -> String {
    match edit {
        SceneEdit::Add {
            parent,
            name,
            class,
        } => ["Add ", class, " “", name, "” under ", named(parent)].concat(),
        SceneEdit::Instance {
            parent,
            name,
            scene,
        } => ["Instance ", scene, " as “", name, "” under ", named(parent)].concat(),
        SceneEdit::Remove { node } => ["Delete ", named(node)].concat(),
        SceneEdit::Rename { node, name } => ["Rename ", named(node), " to “", name, "”"].concat(),
        SceneEdit::ChangeClass { node, class } => {
            ["Change type of ", named(node), " to ", class].concat()
        }
        SceneEdit::Reparent { node, parent } => {
            ["Move ", named(node), " under ", named(parent)].concat()
        }
        SceneEdit::Reorder { node, index } => {
            let place = index.saturating_add(1).to_string();
            ["Move ", named(node), " to place ", &place].concat()
        }
        SceneEdit::Transform2D {
            node,
            position,
            rotation,
            scale,
            skew,
        } => {
            let parts = [
                position.map(|held| ["position ", &listed(&held)].concat()),
                rotation.map(|held| ["rotation ", &degrees(&[held])].concat()),
                scale.map(|held| ["scale ", &listed(&held)].concat()),
                skew.map(|held| ["skew ", &degrees(&[held])].concat()),
            ];
            transformed(node, parts.into_iter().flatten().collect())
        }
        SceneEdit::Transform3D {
            node,
            position,
            rotation,
            scale,
        } => {
            let parts = [
                position.map(|held| ["position ", &listed(&held)].concat()),
                rotation.map(|held| ["rotation ", &degrees(&held)].concat()),
                scale.map(|held| ["scale ", &listed(&held)].concat()),
            ];
            transformed(node, parts.into_iter().flatten().collect())
        }
        SceneEdit::Set {
            node,
            property,
            value,
        } => [
            "Set ",
            property,
            " of ",
            named(node),
            " to ",
            &valued(value),
        ]
        .concat(),
        SceneEdit::Reset { node, property } => ["Reset ", property, " of ", named(node)].concat(),
        SceneEdit::MakeUnique { node, property } => {
            ["Make ", property, " of ", named(node), " unique"].concat()
        }
        SceneEdit::MakeLocal { node } => ["Make ", named(node), " local"].concat(),
        SceneEdit::ClearInheritance => String::from("Clear the inheritance of the scene"),
        SceneEdit::CopyAnimations { from, node } => {
            ["Copy the clips of ", named(from), " to ", named(node)].concat()
        }
        SceneEdit::CreateCollision { node, .. } => ["Make collision of ", named(node)].concat(),
        SceneEdit::CreateRagdoll { node, .. } => ["Make a ragdoll of ", named(node)].concat(),
        SceneEdit::RemoveAnimation { node, animation } => {
            ["Remove the clip ", animation, " of ", named(node)].concat()
        }
        SceneEdit::RenameAnimation {
            node,
            animation,
            name,
        } => [
            "Rename the clip ",
            animation,
            " of ",
            named(node),
            " to ",
            name,
        ]
        .concat(),
        SceneEdit::CopyProperty {
            from,
            node,
            property,
        } => ["Copy ", property, " of ", named(from), " to ", named(node)].concat(),
        SceneEdit::BakeNavigation { node, .. } => ["Bake the navigation of ", named(node)].concat(),
        SceneEdit::Cells { node, cells } => {
            let count = cells.len().to_string();
            ["Paint ", &count, " cells of ", named(node)].concat()
        }
        SceneEdit::Key(clip) => ["Key the clip ", &clip.name, " of ", named(&clip.player)].concat(),
    }
}

/// A value an edit gives, in words.
pub(super) fn valued(value: &PropertyValue) -> String {
    match value {
        PropertyValue::Bool(held) => held.to_string(),
        PropertyValue::Int(held) => held.to_string(),
        PropertyValue::Float(held) => held.to_string(),
        PropertyValue::Text(held) => ["“", held, "”"].concat(),
        PropertyValue::Bus(held) => ["the bus “", held, "” of the game"].concat(),
        PropertyValue::Numbers(held) => listed(held),
        PropertyValue::Texts(held) => {
            let held: Vec<String> = held.iter().map(|held| ["“", held, "”"].concat()).collect();
            held.join(", ")
        }
        PropertyValue::Resource(path) => path.clone(),
        PropertyValue::Resources(paths) => paths.join(", "),
        PropertyValue::New(class) => ["a new ", class].concat(),
        PropertyValue::Node(node) => ["the node ", named(node)].concat(),
        PropertyValue::Nodes(nodes) => {
            let nodes: Vec<&str> = nodes.iter().map(|node| named(node)).collect();
            ["the nodes ", &nodes.join(", ")].concat()
        }
        PropertyValue::Nothing => String::from("nothing"),
    }
}

fn transformed(node: &str, parts: Vec<String>) -> String {
    ["Set on ", named(node), ": ", &parts.join(" · ")].concat()
}
