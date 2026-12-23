//! The reference world the probe calls are measured in, built from code. Both
//! dimensions share one layout on a grid of 32 cells a side: ground to walk
//! with a pillar in one cell of every four by four, an island with no way to it,
//! an asker with a body and sixteen others in its group.

use godot::classes::{
    BoxShape3D, CapsuleShape3D, CharacterBody2D, CharacterBody3D, CircleShape2D, CollisionShape2D,
    CollisionShape3D, NavigationMesh, NavigationPolygon, NavigationRegion2D, NavigationRegion3D,
    Node, Node2D, Node3D, RectangleShape2D, StaticBody2D, StaticBody3D,
};
use godot::prelude::*;

const CELLS: i32 = 32;
/// A cell of the 3D world in metres, and of the 2D world in its units.
pub(super) const CELL: f32 = 2.0;
pub(super) const CELL_FLAT: f32 = 200.0;
const OTHERS: i32 = 16;

fn pillar(column: i32, row: i32) -> bool {
    column % 4 == 2 && row % 4 == 2
}

/// The corners of the grid, then those of the island; and the cells to walk.
fn ground() -> (Vec<(f32, f32)>, Vec<[i32; 4]>) {
    let side = CELLS + 1;
    let mut corners: Vec<(f32, f32)> = (0..side)
        .flat_map(|row| (0..side).map(move |column| (column as f32, row as f32)))
        .collect();
    let mut cells = Vec::new();
    for row in 0..CELLS {
        for column in (0..CELLS).filter(|column| !pillar(*column, row)) {
            let first = row * side + column;
            cells.push([first, first + 1, first + side + 1, first + side]);
        }
    }
    let island = side * side;
    corners.extend([(40.0, 15.0), (42.0, 15.0), (42.0, 17.0), (40.0, 17.0)]);
    cells.push([island, island + 1, island + 2, island + 3]);
    (corners, cells)
}

fn pillars() -> impl Iterator<Item = (f32, f32)> {
    let places = (0..CELLS).flat_map(|row| (0..CELLS).map(move |column| (column, row)));
    places
        .filter(|(column, row)| pillar(*column, *row))
        .map(|(column, row)| (column as f32 + 0.5, row as f32 + 0.5))
}

fn others() -> impl Iterator<Item = (f32, f32)> {
    (0..OTHERS).map(|at| (((at % 4) * 8) as f32 + 4.0, ((at / 4) * 8) as f32 + 4.0))
}

/// The asker of the 3D world, in its first cell.
pub(super) fn volume(root: &mut Gd<Node>) -> Gd<Node> {
    let (corners, cells) = ground();
    let mut mesh = NavigationMesh::new_gd();
    let corners = corners.iter();
    let corners = corners.map(|(x, z)| Vector3::new(x * CELL, 0.0, z * CELL));
    mesh.set_vertices(&corners.collect::<PackedVector3Array>());
    for cell in cells {
        mesh.add_polygon(&PackedInt32Array::from(cell));
    }
    let mut region = NavigationRegion3D::new_alloc();
    region.set_navigation_mesh(&mesh);
    root.add_child(&region);

    let mut block = BoxShape3D::new_gd();
    block.set_size(Vector3::new(1.5, 3.0, 1.5));
    for (x, z) in pillars() {
        let mut shape = CollisionShape3D::new_alloc();
        shape.set_shape(&block);
        let mut body = StaticBody3D::new_alloc();
        body.add_child(&shape);
        body.set_position(Vector3::new(x * CELL, 1.5, z * CELL));
        root.add_child(&body);
    }
    for (x, z) in others() {
        let mut node = Node3D::new_alloc();
        node.set_position(Vector3::new(x * CELL, 0.0, z * CELL));
        node.add_to_group("foes");
        root.add_child(&node);
    }

    let mut capsule = CapsuleShape3D::new_gd();
    capsule.set_radius(0.4);
    let mut shape = CollisionShape3D::new_alloc();
    shape.set_shape(&capsule);
    shape.set_position(Vector3::new(0.0, 1.0, 0.0));
    let mut actor = CharacterBody3D::new_alloc();
    actor.add_child(&shape);
    actor.set_position(Vector3::new(0.5 * CELL, 0.0, 0.5 * CELL));
    root.add_child(&actor);
    actor.upcast()
}

/// The asker of the 2D world, in its first cell.
pub(super) fn flat(root: &mut Gd<Node>) -> Gd<Node> {
    let (corners, cells) = ground();
    let mut mesh = NavigationPolygon::new_gd();
    let corners = corners.iter();
    let corners = corners.map(|(x, y)| Vector2::new(x * CELL_FLAT, y * CELL_FLAT));
    mesh.set_vertices(&corners.collect::<PackedVector2Array>());
    for cell in cells {
        mesh.add_polygon(&PackedInt32Array::from(cell));
    }
    let mut region = NavigationRegion2D::new_alloc();
    region.set_navigation_polygon(&mesh);
    root.add_child(&region);

    let mut block = RectangleShape2D::new_gd();
    block.set_size(Vector2::new(150.0, 150.0));
    for (x, y) in pillars() {
        let mut shape = CollisionShape2D::new_alloc();
        shape.set_shape(&block);
        let mut body = StaticBody2D::new_alloc();
        body.add_child(&shape);
        body.set_position(Vector2::new(x * CELL_FLAT, y * CELL_FLAT));
        root.add_child(&body);
    }
    for (x, y) in others() {
        let mut node = Node2D::new_alloc();
        node.set_position(Vector2::new(x * CELL_FLAT, y * CELL_FLAT));
        node.add_to_group("foes");
        root.add_child(&node);
    }

    let mut circle = CircleShape2D::new_gd();
    circle.set_radius(30.0);
    let mut shape = CollisionShape2D::new_alloc();
    shape.set_shape(&circle);
    let mut actor = CharacterBody2D::new_alloc();
    actor.add_child(&shape);
    actor.set_position(Vector2::new(0.5 * CELL_FLAT, 0.5 * CELL_FLAT));
    root.add_child(&actor);
    actor.upcast()
}
