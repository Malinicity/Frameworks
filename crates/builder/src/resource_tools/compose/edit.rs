//! The edits of a scene.

use super::super::{SetRow, quote};
use super::keys::Clip;
use super::value::PropertyValue;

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
    /// Make a node one of another class where it stands, as Change Type does: its name,
    /// children and groups stay, with every property and connection the new class accepts. What
    /// it does not accept is said in the rows.
    ChangeClass {
        node: String,
        class: String,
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
    /// Give a property of a node this scene writes a value. On an instance that overrides what
    /// the instanced scene says.
    Set {
        node: String,
        property: String,
        value: PropertyValue,
    },
    /// Give a property back what the instanced or inherited scene says of it, or what its class
    /// starts it with, so that this scene no longer writes it.
    Reset {
        node: String,
        property: String,
    },
    /// Keep in the scene a copy of the resource a property of a node holds, with what that
    /// resource holds inside its file; the files it uses stay references. Every such edit of
    /// one request shares the copy of a resource they hold.
    MakeUnique {
        node: String,
        property: String,
    },
    /// The nodes of an instance of an imported file become nodes of the scene, and every
    /// resource they use is kept inside it.
    MakeLocal {
        node: String,
    },
    /// The nodes of the scene this one inherits become its own, as Clear Inheritance: they are
    /// written here with their groups, connections and what this scene overrode, instances stay
    /// instances, and the inherited scene is no longer named. That scene is not changed.
    ClearInheritance,
    /// Every clip of the player at `from` is kept in the scene and added to the player `node`.
    CopyAnimations {
        from: String,
        node: String,
    },
    /// Give a clip of the unnamed library of the player `node` another name.
    RenameAnimation {
        node: String,
        animation: String,
        name: String,
    },
    /// Take a clip out of the unnamed library of a player, as the engine's Manage Animations
    /// does, refused while the scene names it.
    RemoveAnimation {
        node: String,
        animation: String,
    },
    /// Give a `MeshInstance3D` the static body and shapes of its mesh, as the engine's Mesh
    /// menu does.
    CreateCollision {
        node: String,
        shape: Collision,
    },
    /// Give a `Skeleton3D` of this scene the engine's `PhysicalBoneSimulator3D`, with one
    /// `PhysicalBone3D`, capsule and joint for each bone of the table.
    CreateRagdoll {
        node: String,
        bones: Vec<RagdollBone>,
    },
    /// Give a property of a node the value it has on the node `from`, as the Inspector's Copy
    /// Value and Paste Value. A resource stays the one it is, but for one inside an imported
    /// file, of which the scene keeps a copy.
    CopyProperty {
        from: String,
        node: String,
        property: String,
    },
    /// Paint cells of a `TileMapLayer` with tiles of its set, each
    /// `[x, y, source, atlas x, atlas y, alternative]`. A source of -1 erases.
    Cells {
        node: String,
        cells: Vec<[i32; 6]>,
    },
    /// Bake the navigation mesh of a `NavigationRegion3D` or `NavigationRegion2D` from the
    /// nodes of the scene, as its own settings say, and keep it in the scene. An `outline`
    /// replaces the outlines of a 2D region before it is baked.
    BakeNavigation {
        node: String,
        outline: Option<Vec<[f64; 2]>>,
    },
    /// Key a clip on a player of this scene, as the Animation panel does.
    Key(Clip),
}

/// What a row of a change of a node takes and puts, as the edit that makes it does.
pub(in super::super) fn claimed(row: &SetRow) -> Vec<String> {
    let (node, after) = (row.node.clone(), row.after.clone());
    match row.property.as_str() {
        "name" => SceneEdit::Rename { node, name: after },
        "parent" => SceneEdit::Reparent {
            node,
            parent: after,
        },
        _ => SceneEdit::Remove { node },
    }
    .claims()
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

/// One body of a ragdoll.
#[derive(Clone, Debug, PartialEq)]
pub struct RagdollBone {
    /// The bone that becomes a body.
    pub bone: String,
    /// The bone its capsule reaches; empty for the first child of the bone, and with none
    /// the capsule carries on from the parent.
    pub toward: String,
    /// Of the capsule, in the units of the scene; never more than half its length.
    pub radius: f64,
    pub mass: f64,
    /// Of the cone joint to the body above, in degrees.
    pub swing: f64,
    pub twist: f64,
}

impl RagdollBone {
    /// The row as the engine side reads it.
    fn asked(&self) -> String {
        let numbers = [self.radius, self.mass, self.swing, self.twist];
        let numbers = numbers.map(|held| held.to_string()).join(",");
        [
            "[",
            &quote(&self.bone),
            ",",
            &quote(&self.toward),
            ",",
            &numbers,
            "]",
        ]
        .concat()
    }
}

/// The shapes the Mesh menu of the engine's editor makes a static body of.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Collision {
    /// The faces of the mesh, as they are.
    Trimesh,
    /// One convex hull around it.
    Convex,
    /// Convex hulls that together follow its form.
    ConvexPieces,
}

impl Collision {
    pub const ALL: [Self; 3] = [Self::Trimesh, Self::Convex, Self::ConvexPieces];

    pub const fn word(self) -> &'static str {
        match self {
            Self::Trimesh => "trimesh",
            Self::Convex => "convex",
            Self::ConvexPieces => "convex_pieces",
        }
    }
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
            Self::ChangeClass { node, class } => list("change_class", &[node, class], &[]),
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
            Self::Set {
                node,
                property,
                value,
            } => list("set", &[node, property], &[value.written()]),
            Self::Reset { node, property } => list("reset", &[node, property], &[]),
            Self::MakeUnique { node, property } => list("make_unique", &[node, property], &[]),
            Self::MakeLocal { node } => list("make_local", &[node], &[]),
            Self::ClearInheritance => list("clear_inheritance", &[], &[]),
            Self::CopyAnimations { from, node } => list("copy_animations", &[from, node], &[]),
            Self::RenameAnimation {
                node,
                animation,
                name,
            } => list("rename_animation", &[node, animation, name], &[]),
            Self::RemoveAnimation { node, animation } => {
                list("remove_animation", &[node, animation], &[])
            }
            Self::CreateCollision { node, shape } => {
                list("create_collision", &[node], &[quote(shape.word())])
            }
            Self::CreateRagdoll { node, bones } => {
                let rows: Vec<String> = bones.iter().map(RagdollBone::asked).collect();
                list("create_ragdoll", &[node], &rows)
            }
            Self::CopyProperty {
                from,
                node,
                property,
            } => list("copy_property", &[from, node, property], &[]),
            Self::Cells { node, cells } => {
                let cells: Vec<String> = cells
                    .iter()
                    .map(|cell| numbers(Some(&cell.map(f64::from))))
                    .collect();
                let cells = ["[", &cells.join(","), "]"].concat();
                list("cells", &[node], &[cells])
            }
            Self::BakeNavigation { node, outline } => {
                let points = outline.as_ref().map_or_else(
                    || numbers(None),
                    |held| {
                        let points: Vec<String> =
                            held.iter().map(|point| numbers(Some(&point[..]))).collect();
                        ["[", &points.join(","), "]"].concat()
                    },
                );
                list("bake_navigation", &[node], &[points])
            }
            Self::Key(clip) => clip.written(),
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
            Self::Set { node, value, .. } => (node, value.finite()),
            Self::BakeNavigation { node, outline } => {
                let mut held = outline.iter().flatten();
                (node, held.all(|held| finite(held)))
            }
            Self::Key(clip) => (&clip.player, clip.finite()),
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
            // What another scene overrides on the node could be lost without a word.
            Self::Remove { node } | Self::ChangeClass { node, .. } => vec![node.clone()],
            // No other scene names a root by its name: an instance has its own.
            Self::Rename { node, .. } if node == "." => Vec::new(),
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
            Self::Reorder { .. }
            | Self::Transform2D { .. }
            | Self::Transform3D { .. }
            | Self::Set { .. }
            | Self::Reset { .. }
            | Self::MakeUnique { .. }
            | Self::MakeLocal { .. }
            | Self::ClearInheritance
            | Self::CopyAnimations { .. }
            | Self::RenameAnimation { .. }
            | Self::RemoveAnimation { .. }
            | Self::CreateCollision { .. }
            | Self::CreateRagdoll { .. }
            | Self::CopyProperty { .. }
            | Self::Cells { .. }
            | Self::BakeNavigation { .. }
            | Self::Key(_) => Vec::new(),
        }
    }
}
