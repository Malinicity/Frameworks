//! `["create_collision", node, kind]`: the static body and shapes the Mesh menu of the engine's
//! editor makes from a mesh, made by the engine and kept in the scene.

use super::act::{authored, text};
use super::local::under;
use super::{Scene, Stop};
use godot::classes::MeshInstance3D;
use godot::prelude::*;

pub(super) fn create(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let (at, kind) = (text(edit, 1)?, text(edit, 2)?);
    let node = authored(scene, &at)?;
    let failed = |why: &str| Stop::Failed(["tool: ", &at, why].concat());
    let mesh = node.try_cast::<MeshInstance3D>().ok();
    let solid = mesh.filter(|held| {
        let shown = held.get_mesh();
        shown.is_some_and(|shown| shown.get_surface_count() > 0)
    });
    let mut mesh = solid.ok_or_else(|| failed(" is not a MeshInstance3D with a mesh"))?;
    let before = mesh.get_child_count();
    match kind.as_str() {
        "trimesh" => mesh.create_trimesh_collision(),
        "convex" => mesh.create_convex_collision(),
        "convex_pieces" => mesh.create_multiple_convex_collisions(),
        _ => return Err(failed(" takes no collision of that kind")),
    }
    let made = mesh.get_child_count();
    if made == before {
        return Err(failed(" has a mesh no shape can be made of"));
    }
    // The engine names no owner for them under a root, and a node without one is not saved.
    for body in (before..made).filter_map(|index| mesh.get_child(index)) {
        let mut nodes = Vec::new();
        under(&body, &mut nodes);
        for mut held in nodes {
            held.set_owner(&scene.root);
        }
        let place = super::super::place(&scene.root, &body);
        scene.row(&place, "added", String::new(), body.get_class().to_string());
    }
    Ok(())
}
