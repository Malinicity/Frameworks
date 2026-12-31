//! Baking the navigation mesh of a region, kept in the scene.
//!
//! The engine only reads geometry from nodes in a tree. The tree it is given is a copy of the
//! scene made of engine classes alone, so that no code of the game runs while it is baked.

use super::act::{placeable, text};
use super::{Scene, Stop, refuse};
use godot::classes::class_db::ApiType;
use godot::classes::{
    ClassDb, Engine, NavigationMesh, NavigationMeshSourceGeometryData2D,
    NavigationMeshSourceGeometryData3D, NavigationPolygon, NavigationRegion2D, NavigationRegion3D,
    NavigationServer2D, NavigationServer3D, Node, SceneTree,
};
use godot::prelude::*;
use godot::register::info::PropertyUsageFlags;

fn malformed() -> Stop {
    Stop::Failed(String::from("tool: an edit is not well formed"))
}

/// The closest class of `node` that is the engine's own.
fn engine_class(node: &Gd<Node>) -> Option<StringName> {
    let classes = ClassDb::singleton();
    let mut class = StringName::from(&node.get_class());
    while !class.is_empty() {
        let core = classes.class_get_api_type(&class) == ApiType::CORE;
        if core && classes.can_instantiate(&class) {
            return Some(class);
        }
        class = classes.get_parent_class(&class);
    }
    None
}

fn shadow(node: &Gd<Node>) -> Result<Gd<Node>, Stop> {
    let lost = || Stop::Failed(String::from("tool: a node cannot be copied to bake from"));
    let class = engine_class(node).ok_or_else(lost)?;
    let made = ClassDb::singleton().instantiate(&class);
    let mut copy = made.try_to::<Gd<Node>>().map_err(|_| lost())?;
    copy.set_name(&node.get_name());
    let stored = i64::from(PropertyUsageFlags::STORAGE.ord() as u32);
    for item in node.get_property_list().iter_shared() {
        let usage = item.get("usage").and_then(|held| held.try_to::<i64>().ok());
        let name = item.get("name").map(|held| held.stringify().to_string());
        let Some(name) = name.filter(|_| usage.is_some_and(|held| held & stored != 0)) else {
            continue;
        };
        if name == "script" {
            continue;
        }
        let property = StringName::from(name.as_str());
        copy.set(&property, &node.get(&property));
    }
    for group in node.get_groups().iter_shared() {
        copy.add_to_group(&group);
    }
    for child in node.get_children().iter_shared() {
        copy.add_child(&shadow(&child)?);
    }
    Ok(copy)
}

fn outline(edit: &VarArray) -> Result<Option<PackedVector2Array>, Stop> {
    let Some(held) = edit.get(2).filter(|held| !held.is_nil()) else {
        return Ok(None);
    };
    let points = held.try_to::<VarArray>().map_err(|_| malformed())?;
    let mut made = PackedVector2Array::new();
    for point in points.iter_shared() {
        let pair = point.try_to::<VarArray>().map_err(|_| malformed())?;
        let number = |index| pair.get(index).and_then(|held| held.try_to::<f64>().ok());
        let (x, y) = number(0).zip(number(1)).ok_or_else(malformed)?;
        made.push(Vector2::new(x as f32, y as f32));
    }
    Ok(Some(made))
}

fn said(polygons: i32) -> String {
    [&polygons.to_string(), " polygons"].concat()
}

/// Bake the region of the copy at `at` into `mesh`, as the engine does for that region.
fn solid(at: &Gd<Node>, mesh: &Gd<NavigationMesh>) {
    let data = NavigationMeshSourceGeometryData3D::new_gd();
    let mut server = NavigationServer3D::singleton();
    server.parse_source_geometry_data(mesh, &data, at);
    server.bake_from_source_geometry_data(mesh, &data);
}

fn flat(at: &Gd<Node>, polygon: &Gd<NavigationPolygon>) {
    let data = NavigationMeshSourceGeometryData2D::new_gd();
    let mut server = NavigationServer2D::singleton();
    server.parse_source_geometry_data(polygon, &data, at);
    server.bake_from_source_geometry_data(polygon, &data);
}

/// Run `ask` on the node at `at` of a copy of the scene that stands in the tree.
pub(super) fn in_tree<T>(
    scene: &Scene,
    at: &str,
    ask: impl FnOnce(&Gd<Node>) -> T,
) -> Result<T, Stop> {
    let lost = || Stop::Failed(String::from("tool: there is no tree to bake in"));
    let tree = Engine::singleton().get_main_loop();
    let tree = tree.and_then(|held| held.try_cast::<SceneTree>().ok());
    // The node that runs the tool: the root of the window takes no child while it starts.
    let mut host = tree
        .and_then(|tree| tree.get_current_scene())
        .ok_or_else(lost)?;
    let copy = shadow(&scene.root)?;
    host.add_child(&copy);
    let region = if at == "." {
        Some(copy.clone())
    } else {
        copy.get_node_or_null(&NodePath::from(at))
    };
    let found = region.map(|region| ask(&region));
    copy.free();
    found.ok_or_else(|| refuse("missing", "node", at))
}

/// The mesh of a region is replaced by one of the scene's own with the same settings, so that
/// a file or another scene that held it is left as it was.
///
/// `["bake_navigation", node, outline or null]`.
pub(super) fn bake(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let at = text(edit, 1)?;
    let node = placeable(scene, &at)?;
    let outline = outline(edit)?;
    let uncopied = || Stop::Failed(String::from("tool: the navigation mesh cannot be copied"));
    if let Ok(mut region) = node.clone().try_cast::<NavigationRegion3D>() {
        if outline.is_some() {
            return Err(refuse("no_outline", "node", &at));
        }
        let held = region.get_navigation_mesh();
        let before = held.as_ref().map_or(0, |held| held.get_polygon_count());
        let mesh = match held {
            Some(held) => held.duplicate_resource_ex().done_or_null(),
            None => Some(NavigationMesh::new_gd()),
        };
        let mesh = mesh.ok_or_else(uncopied)?;
        in_tree(scene, &at, |copy| solid(copy, &mesh))?;
        let after = mesh.get_polygon_count();
        if after == 0 {
            return Err(refuse("nothing_baked", "node", &at));
        }
        region.set_navigation_mesh(&mesh);
        scene.row(&at, "navigation_mesh", said(before), said(after));
        return Ok(());
    }
    let Ok(mut region) = node.try_cast::<NavigationRegion2D>() else {
        return Err(refuse("not_region", "node", &at));
    };
    let held = region.get_navigation_polygon();
    let before = held.as_ref().map_or(0, |held| held.get_polygon_count());
    let polygon = match held {
        Some(held) => held.duplicate_resource_ex().done_or_null(),
        None => Some(NavigationPolygon::new_gd()),
    };
    let mut polygon = polygon.ok_or_else(uncopied)?;
    if let Some(outline) = outline {
        polygon.clear_outlines();
        polygon.add_outline(&outline);
    }
    in_tree(scene, &at, |copy| flat(copy, &polygon))?;
    let after = polygon.get_polygon_count();
    if after == 0 {
        return Err(refuse("nothing_baked", "node", &at));
    }
    region.set_navigation_polygon(&polygon);
    scene.row(&at, "navigation_polygon", said(before), said(after));
    Ok(())
}
