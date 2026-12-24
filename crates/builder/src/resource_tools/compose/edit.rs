//! The edits of a scene and why one is refused.

use super::super::quote;

/// One edit. A node is named by its place from the root of the scene, `.` for the root, as
/// [`crate::SceneNode::path`] gives it. Each edit names nodes as the ones before it left them.
#[derive(Clone, Debug, PartialEq)]
pub enum SceneEdit {
    /// A new child of an engine class, or of one of the project's native libraries.
    Add {
        parent: String,
        name: String,
        class: String,
    },
    /// A new instance of the scene at `scene`, a `res://` path.
    Instance {
        parent: String,
        name: String,
        scene: String,
    },
    Remove {
        node: String,
    },
    Rename {
        node: String,
        name: String,
    },
    /// Put a node under another, as its last child. Its place relative to its parent is kept.
    Reparent {
        node: String,
        parent: String,
    },
    /// Where a node stands among the children of its parent, from 0.
    Reorder {
        node: String,
        index: usize,
    },
    /// What is `None` stays as it is. Rotation and skew are in radians.
    Transform2D {
        node: String,
        position: Option<[f64; 2]>,
        rotation: Option<f64>,
        scale: Option<[f64; 2]>,
        skew: Option<f64>,
    },
    /// What is `None` stays as it is. The rotation is in radians, in the order of the node.
    Transform3D {
        node: String,
        position: Option<[f64; 3]>,
        rotation: Option<[f64; 3]>,
        scale: Option<[f64; 3]>,
    },
}

/// The numbers as a list of JSON, or `null` when there are none.
fn numbers(held: Option<&[f64]>) -> String {
    held.map_or_else(
        || String::from("null"),
        |held| {
            let held: Vec<String> = held.iter().map(f64::to_string).collect();
            ["[", &held.join(","), "]"].concat()
        },
    )
}

fn list(word: &str, texts: &[&str], rest: &[String]) -> String {
    let mut items = vec![quote(word)];
    items.extend(texts.iter().map(|held| quote(held)));
    items.extend_from_slice(rest);
    ["[", &items.join(","), "]"].concat()
}

/// `name` under the node at `parent`.
fn child(parent: &str, name: &str) -> String {
    if parent == "." {
        name.to_owned()
    } else {
        [parent, "/", name].concat()
    }
}

impl SceneEdit {
    pub(super) fn written(&self) -> String {
        match self {
            Self::Add {
                parent,
                name,
                class,
            } => list("add", &[parent, name, class], &[]),
            Self::Instance {
                parent,
                name,
                scene,
            } => list("instance", &[parent, name, scene], &[]),
            Self::Remove { node } => list("remove", &[node], &[]),
            Self::Rename { node, name } => list("rename", &[node, name], &[]),
            Self::Reparent { node, parent } => list("reparent", &[node, parent], &[]),
            Self::Reorder { node, index } => list("reorder", &[node], &[index.to_string()]),
            Self::Transform2D {
                node,
                position,
                rotation,
                scale,
                skew,
            } => {
                let held = [
                    numbers(position.as_ref().map(|held| &held[..])),
                    numbers(rotation.as_ref().map(std::slice::from_ref)),
                    numbers(scale.as_ref().map(|held| &held[..])),
                    numbers(skew.as_ref().map(std::slice::from_ref)),
                ];
                list("place_2d", &[node], &held)
            }
            Self::Transform3D {
                node,
                position,
                rotation,
                scale,
            } => {
                let held = [position, rotation, scale];
                let held = held.map(|held| numbers(held.as_ref().map(|held| &held[..])));
                list("place_3d", &[node], &held)
            }
        }
    }

    /// The node whose numbers are not all finite.
    pub(super) fn unwritable(&self) -> Option<&str> {
        let finite = |held: &[f64]| held.iter().all(|held| held.is_finite());
        let (node, all) = match self {
            Self::Transform2D {
                node,
                position,
                rotation,
                scale,
                skew,
            } => {
                let pairs = position.iter().chain(scale).all(|held| finite(held));
                let ones = rotation.iter().chain(skew).all(|held| held.is_finite());
                (node, pairs && ones)
            }
            Self::Transform3D {
                node,
                position,
                rotation,
                scale,
            } => {
                let mut held = position.iter().chain(rotation).chain(scale);
                (node, held.all(|held| finite(held)))
            }
            _ => return None,
        };
        (!all).then_some(node)
    }

    /// The places that other scenes may not name for the edit to be made: the node it takes
    /// from where it is, and the one it puts a node at.
    pub(super) fn claims(&self) -> Vec<String> {
        match self {
            Self::Add { parent, name, .. } | Self::Instance { parent, name, .. } => {
                vec![child(parent, name)]
            }
            Self::Remove { node } => vec![node.clone()],
            Self::Rename { node, name } => {
                let parent = node.rsplit_once('/').map_or(".", |(parent, _)| parent);
                let renamed = child(parent, name);
                if renamed == *node {
                    Vec::new()
                } else {
                    vec![node.clone(), renamed]
                }
            }
            Self::Reparent { node, parent } => {
                let name = node.rsplit('/').next().map_or("", |held| held);
                let moved = child(parent, name);
                if moved == *node {
                    Vec::new()
                } else {
                    vec![node.clone(), moved]
                }
            }
            Self::Reorder { .. } | Self::Transform2D { .. } | Self::Transform3D { .. } => {
                Vec::new()
            }
        }
    }
}

/// Why an edit is not made. Nothing is written when one is refused.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// The root is not removed, renamed, moved or reordered.
    Root,
    Missing {
        node: String,
    },
    /// The node is written in a scene this one instances.
    Instanced {
        node: String,
    },
    /// The node comes from the scene this one inherits.
    Inherited {
        node: String,
    },
    BadName {
        name: String,
    },
    NameTaken {
        name: String,
    },
    /// A node under itself.
    Cycle {
        node: String,
    },
    /// Not a class of nodes the engine can make; a game class needs the library installed.
    UnknownClass {
        class: String,
    },
    NotAScene {
        scene: String,
    },
    /// A scene inside itself.
    Recursive {
        scene: String,
    },
    Index {
        index: usize,
    },
    /// Not a node of the kind the transform is for.
    WrongKind {
        node: String,
    },
    NotFinite {
        node: String,
    },
    /// A property of the node `by` would no longer reach what it reaches.
    Referenced {
        by: String,
        property: String,
        /// Empty for a node held as a value.
        path: String,
    },
    /// A saved signal connection between `node`, which emits, and `other` would be lost.
    Connected {
        node: String,
        other: String,
    },
    /// Another scene made of this one names the node, or the place a node would take.
    NamedElsewhere {
        file: String,
    },
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let told: [&str; 5] = match self {
            Self::Root => ["The root of a scene stays where it is", "", "", "", ""],
            Self::Missing { node } => ["The scene has no node ", node, "", "", ""],
            Self::Instanced { node } => [node, " belongs to an instanced scene", "", "", ""],
            Self::Inherited { node } => [node, " is inherited from another scene", "", "", ""],
            Self::BadName { name } => ["A node cannot be called ", name, "", "", ""],
            Self::NameTaken { name } => ["There is already a node called ", name, "", "", ""],
            Self::Cycle { node } => [node, " cannot go under itself", "", "", ""],
            Self::UnknownClass { class } => ["No node can be made of ", class, "", "", ""],
            Self::NotAScene { scene } => [scene, " is not a scene that can be used", "", "", ""],
            Self::Recursive { scene } => [scene, " would be inside itself", "", "", ""],
            Self::Index { index } => {
                let index = index.to_string();
                return ["There is no place ", &index, " among the children"]
                    .iter()
                    .try_for_each(|part| out.write_str(part));
            }
            Self::WrongKind { node } => [node, " has no transform of that kind", "", "", ""],
            Self::NotFinite { node } => ["A number for ", node, " is not finite", "", ""],
            Self::Referenced { by, property, path } => {
                ["The ", property, " of ", by, " would lose its target "]
                    .iter()
                    .try_for_each(|part| out.write_str(part))?;
                return out.write_str(path);
            }
            Self::Connected { node, other } => [
                "A signal connection from ",
                node,
                " to ",
                other,
                " would be lost",
            ],
            Self::NamedElsewhere { file } => [file, " names that node", "", "", ""],
        };
        told.iter().try_for_each(|part| out.write_str(part))
    }
}
