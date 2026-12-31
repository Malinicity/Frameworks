//! The way the engine finds across the navigation meshes of a scene.
//!
//! The scene is copied into the tree, as for a bake, and asked on the map its regions join, so
//! that layers, links, transforms and the settings of the project count as they do in the game.
//!
//! `["route", from, to, settings]`: each end the path of a node, or a list of two or three
//! numbers. The settings are those of the project, which the copy does not hold: for 3D the
//! cell size, cell height, edge margin and whether edges connect, then for 2D the cell size,
//! edge margin and whether edges connect. A setting the project leaves alone is null.

use super::super::refs;
use super::act::text;
use super::bake::in_tree;
use super::{Scene, Stop, refuse};
use godot::classes::{
    NavigationRegion2D, NavigationRegion3D, NavigationServer2D, NavigationServer3D, Node, Node2D,
    Node3D,
};
use godot::prelude::*;

/// How near the end of a way must be to the closest walkable point of the place asked for, for
/// the way to reach it.
const REACHED: f32 = 0.05;

fn malformed() -> Stop {
    Stop::Failed(String::from("tool: an edit is not well formed"))
}

enum End {
    At(String),
    Point(Vec<f32>),
}

impl End {
    fn read(edit: &VarArray, index: usize) -> Result<Self, Stop> {
        let held = edit.get(index).ok_or_else(malformed)?;
        let Ok(list) = held.try_to::<VarArray>() else {
            return Ok(Self::At(held.stringify().to_string()));
        };
        let number = |held: Variant| held.try_to::<f64>().map(|held| held as f32);
        let point = list.iter_shared().map(number).collect::<Result<_, _>>();
        Ok(Self::Point(point.map_err(|_| malformed())?))
    }

    fn said(&self) -> String {
        match self {
            Self::At(at) => at.clone(),
            Self::Point(point) => ["a point of ", &point.len().to_string(), " numbers"].concat(),
        }
    }

    fn unplaced(&self) -> Stop {
        refuse("not_a_place", "node", &self.said())
    }

    /// Whether the end lies in 3D; the other end then has to as well.
    fn solid(&self, root: &Gd<Node>) -> Result<bool, Stop> {
        match self {
            Self::At(at) => Ok(node_at(root, at)?.try_cast::<Node3D>().is_ok()),
            Self::Point(point) => Ok(point.len() == 3),
        }
    }

    fn in_space(&self, root: &Gd<Node>) -> Result<Vector3, Stop> {
        match self {
            Self::At(at) => node_at(root, at)?
                .try_cast::<Node3D>()
                .map(|node| node.get_global_position())
                .map_err(|_| self.unplaced()),
            Self::Point(point) => match point.as_slice() {
                [x, y, z] => Ok(Vector3::new(*x, *y, *z)),
                _ => Err(self.unplaced()),
            },
        }
    }

    fn on_plane(&self, root: &Gd<Node>) -> Result<Vector2, Stop> {
        match self {
            Self::At(at) => node_at(root, at)?
                .try_cast::<Node2D>()
                .map(|node| node.get_global_position())
                .map_err(|_| self.unplaced()),
            Self::Point(point) => match point.as_slice() {
                [x, y] => Ok(Vector2::new(*x, *y)),
                _ => Err(self.unplaced()),
            },
        }
    }
}

fn node_at(root: &Gd<Node>, at: &str) -> Result<Gd<Node>, Stop> {
    if at == "." {
        return Ok(root.clone());
    }
    root.get_node_or_null(&NodePath::from(at))
        .ok_or_else(|| refuse("missing", "node", at))
}

fn number(settings: &VarArray, at: usize) -> Option<f32> {
    let held = settings.get(at)?.try_to::<f64>().ok()?;
    Some(held as f32)
}

fn flag(settings: &VarArray, at: usize) -> Option<bool> {
    settings.get(at)?.try_to::<bool>().ok()
}

/// What was found, as the application reads it.
fn answered(points: Vec<Vec<f32>>, length: f32, off: [f32; 2], reaches: bool) -> VarDictionary {
    let mut list = VarArray::new();
    for point in points {
        let point: VarArray = point
            .into_iter()
            .map(|held| f64::from(held).to_variant())
            .collect();
        list.push(&point.to_variant());
    }
    let [from_off, to_off] = off;
    let mut route = VarDictionary::new();
    route.set("reaches", reaches);
    route.set("length", f64::from(length));
    route.set("from_off", f64::from(from_off));
    route.set("to_off", f64::from(to_off));
    route.set("points", &list);
    let mut answer = VarDictionary::new();
    answer.set("route", &route);
    answer
}

fn solid(
    root: &Gd<Node>,
    from: &End,
    to: &End,
    settings: &VarArray,
) -> Result<VarDictionary, Stop> {
    let (from, to) = (from.in_space(root)?, to.in_space(root)?);
    let regions: Vec<Gd<NavigationRegion3D>> = refs::tree(root)
        .into_iter()
        .filter_map(|node| node.try_cast::<NavigationRegion3D>().ok())
        .collect();
    let map = regions
        .iter()
        .find(|region| region.is_enabled())
        .map(|region| region.get_navigation_map())
        .ok_or_else(|| refuse("no_region", "node", "."))?;
    let mut server = NavigationServer3D::singleton();
    server.map_set_use_async_iterations(map, false);
    for region in &regions {
        server.region_set_use_async_iterations(region.get_rid(), false);
    }
    if let Some(size) = number(settings, 0) {
        server.map_set_cell_size(map, size);
    }
    if let Some(height) = number(settings, 1) {
        server.map_set_cell_height(map, height);
    }
    if let Some(margin) = number(settings, 2) {
        server.map_set_edge_connection_margin(map, margin);
    }
    if let Some(connect) = flag(settings, 3) {
        server.map_set_use_edge_connections(map, connect);
    }
    server.map_force_update(map);
    let found = server.map_get_path(map, from, to, true);
    let points = found.as_slice();
    let nearest = [from, to].map(|point| server.map_get_closest_point(map, point));
    let [near_from, near_to] = nearest;
    let reaches = points
        .last()
        .is_some_and(|last| last.distance_to(near_to) <= REACHED);
    let length = points
        .iter()
        .zip(points.iter().skip(1))
        .map(|(one, next)| one.distance_to(*next))
        .sum();
    let off = [from.distance_to(near_from), to.distance_to(near_to)];
    let points = points.iter().map(|held| vec![held.x, held.y, held.z]);
    Ok(answered(points.collect(), length, off, reaches))
}

fn flat(root: &Gd<Node>, from: &End, to: &End, settings: &VarArray) -> Result<VarDictionary, Stop> {
    let (from, to) = (from.on_plane(root)?, to.on_plane(root)?);
    let regions: Vec<Gd<NavigationRegion2D>> = refs::tree(root)
        .into_iter()
        .filter_map(|node| node.try_cast::<NavigationRegion2D>().ok())
        .collect();
    let map = regions
        .iter()
        .find(|region| region.is_enabled())
        .map(|region| region.get_navigation_map())
        .ok_or_else(|| refuse("no_region", "node", "."))?;
    let mut server = NavigationServer2D::singleton();
    server.map_set_use_async_iterations(map, false);
    for region in &regions {
        server.region_set_use_async_iterations(region.get_rid(), false);
    }
    if let Some(size) = number(settings, 4) {
        server.map_set_cell_size(map, size);
    }
    if let Some(margin) = number(settings, 5) {
        server.map_set_edge_connection_margin(map, margin);
    }
    if let Some(connect) = flag(settings, 6) {
        server.map_set_use_edge_connections(map, connect);
    }
    server.map_force_update(map);
    let found = server.map_get_path(map, from, to, true);
    let points = found.as_slice();
    let nearest = [from, to].map(|point| server.map_get_closest_point(map, point));
    let [near_from, near_to] = nearest;
    let reaches = points
        .last()
        .is_some_and(|last| last.distance_to(near_to) <= REACHED);
    let length = points
        .iter()
        .zip(points.iter().skip(1))
        .map(|(one, next)| one.distance_to(*next))
        .sum();
    let off = [from.distance_to(near_from), to.distance_to(near_to)];
    let points = points.iter().map(|held| vec![held.x, held.y]);
    Ok(answered(points.collect(), length, off, reaches))
}

pub(super) fn find(scene: &Scene, edit: &VarArray) -> Result<VarDictionary, Stop> {
    // The word is the first item.
    text(edit, 0)?;
    let (from, to) = (End::read(edit, 1)?, End::read(edit, 2)?);
    let settings = edit.get(3).and_then(|held| held.try_to::<VarArray>().ok());
    let settings = settings.ok_or_else(malformed)?;
    in_tree(scene, ".", |root| {
        if from.solid(root)? {
            solid(root, &from, &to, &settings)
        } else {
            flat(root, &from, &to, &settings)
        }
    })?
}
