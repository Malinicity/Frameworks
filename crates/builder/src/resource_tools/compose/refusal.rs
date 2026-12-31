//! Why an edit of a scene is not made, and what the engine answers it with.

use super::super::answer::bounded;
use crate::json::Json;
use crate::store::StoreError;

/// Why an edit is not made. Nothing is written when one is refused.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// The root is not removed, moved or reordered.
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
    /// The inheritance was to be cleared of a scene that inherits no other.
    NotInherited,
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
    /// Not a property the node keeps in its scene and lets be set.
    NoProperty {
        node: String,
        property: String,
    },
    /// A call was keyed to a method the node does not have.
    NoMethod {
        node: String,
        method: String,
    },
    /// The property takes another type or class of value, or did not keep the one given.
    BadValue {
        node: String,
        property: String,
    },
    /// A bake was asked of a node that is no navigation region.
    NotRegion {
        node: String,
    },
    /// A way was asked of a scene without an enabled navigation region of that space.
    NoRegion {
        node: String,
    },
    /// An end of a way is no node with a position, or a point of the wrong size.
    NotAPlace {
        node: String,
    },
    /// An outline was given to a region that takes none.
    NoOutline {
        node: String,
    },
    /// The bake found nothing that could be walked on, and left the region as it was.
    NothingBaked {
        node: String,
    },
    /// The property to be made unique holds no resource.
    NoResource {
        node: String,
        property: String,
    },
    /// The file is one the engine imports, which is not copied into a scene.
    Imported {
        path: String,
    },
    /// Cells were painted on what is no `TileMapLayer` with a tile set.
    NotTiles {
        node: String,
    },
    /// The tile set has no tile a cell asks for.
    NoTile {
        node: String,
        cell: String,
    },
    /// The scene would still write the property after it was reset.
    Unresettable {
        node: String,
        property: String,
    },
    NotAResource {
        path: String,
    },
    /// A file of the disk that is not there, or whose kind no scene can hold as it is.
    NotEmbeddable {
        path: String,
    },
    /// A file the engine imports and has not: it knows no way to load it yet.
    NotImported {
        path: String,
    },
    /// Not a class of resources the engine can make anew.
    NotCreatable {
        class: String,
    },
    /// A property of a resource the scene does not hold itself: one of a file, of another
    /// scene, or none at all.
    NotOwn {
        node: String,
        property: String,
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
            Self::NotInherited => ["The scene inherits no other scene", "", "", "", ""],
            Self::BadName { name } => ["A node cannot be called ", name, "", "", ""],
            Self::NameTaken { name } => ["There is already a node called ", name, "", "", ""],
            Self::Cycle { node } => [node, " cannot go under itself", "", "", ""],
            Self::UnknownClass { class } => [
                "No node can be made of ",
                class,
                "; a class of the game, of Frameworks or of an extension is there once the \
                 project is built",
                "",
                "",
            ],
            Self::NotAScene { scene } => [scene, " is not a scene that can be used", "", "", ""],
            Self::Recursive { scene } => [scene, " would be inside itself", "", "", ""],
            Self::Index { index } => {
                let index = index.to_string();
                return ["There is no place ", &index, " among the children"]
                    .iter()
                    .try_for_each(|part| out.write_str(part));
            }
            Self::WrongKind { node } => [node, " has no transform of that kind", "", "", ""],
            Self::NotRegion { node } => [node, " is not a navigation region", "", "", ""],
            Self::NoRegion { node } => [
                node,
                " holds no enabled navigation region for those ends",
                "",
                "",
                "",
            ],
            Self::NotAPlace { node } => [node, " is not a place a way can end at", "", "", ""],
            Self::NoOutline { node } => {
                [node, " takes no outline; only a 2D region does", "", "", ""]
            }
            Self::NothingBaked { node } => {
                ["The bake of ", node, " found nothing to walk on", "", ""]
            }
            Self::NotFinite { node } => ["A number for ", node, " is not finite", "", ""],
            Self::NoProperty { node, property } => {
                [node, " has no property ", property, " that can be set", ""]
            }
            Self::NoResource { node, property } => [
                "The ",
                property,
                " of ",
                node,
                " holds no resource to make unique",
            ],
            Self::Imported { path } => [path, " is imported and stays a reference", "", "", ""],
            Self::NotTiles { node } => [node, " is not a TileMapLayer with a tile set", "", "", ""],
            Self::NoTile { node, cell } => {
                ["The tile set of ", node, " has no tile for ", cell, ""]
            }
            Self::NoMethod { node, method } => [node, " has no method ", method, " to call", ""],
            Self::BadValue { node, property } => {
                ["The ", property, " of ", node, " does not take that value"]
            }
            Self::Unresettable { node, property } => {
                ["The ", property, " of ", node, " cannot be reset"]
            }
            Self::NotAResource { path } => [path, " is not a resource of the project", "", "", ""],
            Self::NotImported { path } => [path, " was not imported: import it first", "", "", ""],
            Self::NotEmbeddable { path } => [
                path,
                " is not a file a scene can hold: a picture (png, jpg, webp, svg, bmp, tga, ",
                "hdr, exr) or a font (ttf, otf, woff, woff2) that is there",
                "",
                "",
            ],
            Self::NotCreatable { class } => ["No resource can be made of ", class, "", "", ""],
            Self::NotOwn { node, property } => [
                "The ",
                property,
                " of ",
                node,
                " holds no resource of this scene; give it a new one, or change its file",
            ],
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

/// The refusal the engine answered with.
pub(super) fn answered(held: &Json) -> Result<Refusal, StoreError> {
    let said = |key: &str| bounded(held, key);
    Ok(match said("code")?.as_str() {
        "root" => Refusal::Root,
        "missing" => Refusal::Missing {
            node: said("node")?,
        },
        "instanced" => Refusal::Instanced {
            node: said("node")?,
        },
        "inherited" => Refusal::Inherited {
            node: said("node")?,
        },
        "not_inherited" => Refusal::NotInherited,
        "bad_name" => Refusal::BadName {
            name: said("name")?,
        },
        "name_taken" => Refusal::NameTaken {
            name: said("name")?,
        },
        "cycle" => Refusal::Cycle {
            node: said("node")?,
        },
        "unknown_class" => Refusal::UnknownClass {
            class: said("class")?,
        },
        "not_a_scene" => Refusal::NotAScene {
            scene: said("scene")?,
        },
        "recursive" => Refusal::Recursive {
            scene: said("scene")?,
        },
        "index" => Refusal::Index {
            index: said("index")?
                .parse()
                .map_err(|_| StoreError::Refused("the answer is not well formed"))?,
        },
        "wrong_kind" => Refusal::WrongKind {
            node: said("node")?,
        },
        "not_region" => Refusal::NotRegion {
            node: said("node")?,
        },
        "no_region" => Refusal::NoRegion {
            node: said("node")?,
        },
        "not_a_place" => Refusal::NotAPlace {
            node: said("node")?,
        },
        "no_outline" => Refusal::NoOutline {
            node: said("node")?,
        },
        "nothing_baked" => Refusal::NothingBaked {
            node: said("node")?,
        },
        "no_property" => Refusal::NoProperty {
            node: said("node")?,
            property: said("property")?,
        },
        "no_resource" => Refusal::NoResource {
            node: said("node")?,
            property: said("property")?,
        },
        "imported" => Refusal::Imported {
            path: said("path")?,
        },
        "not_tiles" => Refusal::NotTiles {
            node: said("node")?,
        },
        "no_tile" => Refusal::NoTile {
            node: said("node")?,
            cell: said("cell")?,
        },
        "no_method" => Refusal::NoMethod {
            node: said("node")?,
            method: said("method")?,
        },
        "bad_value" => Refusal::BadValue {
            node: said("node")?,
            property: said("property")?,
        },
        "unresettable" => Refusal::Unresettable {
            node: said("node")?,
            property: said("property")?,
        },
        "not_a_resource" => Refusal::NotAResource {
            path: said("path")?,
        },
        "not_creatable" => Refusal::NotCreatable {
            class: said("class")?,
        },
        "not_own" => Refusal::NotOwn {
            node: said("node")?,
            property: said("property")?,
        },
        "referenced" => Refusal::Referenced {
            by: said("by")?,
            property: said("property")?,
            path: said("path")?,
        },
        "connected" => Refusal::Connected {
            node: said("node")?,
            other: said("other")?,
        },
        _ => return Err(StoreError::Refused("the answer is not well formed")),
    })
}
