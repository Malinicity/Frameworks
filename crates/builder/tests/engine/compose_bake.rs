//! A navigation mesh is baked from the nodes of a scene and kept inside it; a file that held
//! the settings of the region is left as it was.

use super::super::Game;
use crate::support::Outcome;
use builder::{ComposeError, Composition, Refusal, Route, SceneEdit, Waypoint, route};
use std::fs;
use std::sync::atomic::AtomicBool;

// Two floors with 20 units of nothing between them, a marker and a node without a position.
const APART: &str = "[gd_scene format=3]\n\n[sub_resource type=\"BoxMesh\" id=\"slab\"]\nsize = Vector3(10, 1, 10)\n\n[node name=\"Level\" type=\"Node3D\"]\n\n[node name=\"Region\" type=\"NavigationRegion3D\" parent=\".\"]\n\n[node name=\"Near\" type=\"MeshInstance3D\" parent=\"Region\"]\nmesh = SubResource(\"slab\")\n\n[node name=\"Far\" type=\"MeshInstance3D\" parent=\"Region\"]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 30, 0, 0)\nmesh = SubResource(\"slab\")\n\n[node name=\"Start\" type=\"Marker3D\" parent=\".\"]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, -3, 1, 0)\n\n[node name=\"Plain\" type=\"Node\" parent=\".\"]\n";

fn way(
    game: &Game,
    scene: &str,
    (from, to): (&Waypoint, &Waypoint),
) -> Result<Route, ComposeError> {
    let request = Composition {
        root: &game.state,
        engine: Some(&game.engine),
        project: &game.project,
        scene,
        edits: &[],
    };
    route(&request, from, to, &AtomicBool::new(false))
}

fn refused(game: &Game, scene: &str, ends: (&Waypoint, &Waypoint), expected: &Refusal) {
    let done = way(game, scene, ends);
    assert!(
        matches!(&done, Err(ComposeError::Refused(why)) if why == expected),
        "{ends:?} was not refused as {expected:?}: {done:?}"
    );
}

const AGENT: &str =
    "[gd_resource type=\"NavigationMesh\" format=3]\n\n[resource]\nagent_radius = 1.0\n";
const SOLID: &str = "[gd_scene format=3]\n\n[ext_resource type=\"NavigationMesh\" path=\"res://agent.tres\" id=\"1\"]\n\n[sub_resource type=\"BoxMesh\" id=\"slab\"]\nsize = Vector3(20, 1, 20)\n\n[node name=\"Level\" type=\"Node3D\"]\n\n[node name=\"Region\" type=\"NavigationRegion3D\" parent=\".\"]\n\n[node name=\"Floor\" type=\"MeshInstance3D\" parent=\"Region\"]\nmesh = SubResource(\"slab\")\n\n[node name=\"Filed\" type=\"NavigationRegion3D\" parent=\".\"]\nnavigation_mesh = ExtResource(\"1\")\n\n[node name=\"Ground\" type=\"StaticBody3D\" parent=\"Filed\"]\n\n[node name=\"Shape\" type=\"CollisionShape3D\" parent=\"Filed/Ground\"]\nshape = SubResource(\"solid\")\n\n[node name=\"Bare\" type=\"NavigationRegion3D\" parent=\".\"]\n";
const FLAT: &str = "[gd_scene format=3]\n\n[node name=\"Map\" type=\"Node2D\"]\n\n[node name=\"Area\" type=\"NavigationRegion2D\" parent=\".\"]\n";

const DOOR: &str = "[gd_scene format=3]\n\n[sub_resource type=\"BoxMesh\" id=\"pane\"]\n\n[node name=\"Door\" type=\"Node3D\"]\n\n[node name=\"Pane\" type=\"MeshInstance3D\" parent=\".\"]\nmesh = SubResource(\"pane\")\n\n[node name=\"Light\" type=\"OmniLight3D\" parent=\".\"]\n";
// The light is written differently inside the instance, which is not marked editable.
const HALL: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://door.tscn\" id=\"1\"]\n\n[sub_resource type=\"BoxMesh\" id=\"slab\"]\nsize = Vector3(20, 1, 20)\n\n[node name=\"Hall\" type=\"Node3D\"]\n\n[node name=\"Region\" type=\"NavigationRegion3D\" parent=\".\"]\n\n[node name=\"Floor\" type=\"MeshInstance3D\" parent=\"Region\"]\nmesh = SubResource(\"slab\")\n\n[node name=\"Show\" type=\"MeshInstance3D\" parent=\".\"]\n\n[node name=\"Door\" parent=\".\" instance=ExtResource(\"1\")]\n\n[node name=\"Light\" parent=\"Door\" index=\"1\"]\nomni_range = 9.0\n";

fn bake(node: &str, outline: Option<Vec<[f64; 2]>>) -> SceneEdit {
    SceneEdit::BakeNavigation {
        node: node.into(),
        outline,
    }
}

#[test]
fn what_a_scene_holds_inside_instances_is_kept_when_it_is_saved() -> Outcome {
    let game = Game::new("compose-overrides")?;
    for (file, text) in [("door.tscn", DOOR), ("hall.tscn", HALL)] {
        fs::write(game.project.join(file), text)?;
    }
    let scene = "res://hall.tscn";
    let text = game.publish(&game.compose(scene, &[bake("Region", None)])?)?;
    assert!(text.contains("omni_range = 9.0"), "{text}");
    assert!(text.contains("[editable path=\"Door\"]"), "{text}");
    // A mesh another scene holds inside is copied, as it would be written.
    let copy = SceneEdit::CopyProperty {
        from: "Door/Pane".into(),
        node: "Show".into(),
        property: "mesh".into(),
    };
    let text = game.publish(&game.compose(scene, &[copy])?)?;
    assert!(text.contains("mesh = SubResource(\"BoxMesh_"), "{text}");
    assert!(text.contains("omni_range = 9.0"), "{text}");
    // Made local, the node is no instance to be edited, and what it held stays.
    let local = SceneEdit::MakeLocal {
        node: "Door".into(),
    };
    let text = game.publish(&game.compose(scene, &[local])?)?;
    assert!(!text.contains("[editable"), "{text}");
    assert!(text.contains("omni_range = 9.0"), "{text}");
    Ok(())
}

#[test]
fn a_navigation_mesh_is_baked_and_kept_in_the_scene() -> Outcome {
    let game = Game::new("compose-bake")?;
    let solid = SOLID.replace(
        "size = Vector3(20, 1, 20)\n",
        "size = Vector3(20, 1, 20)\n\n[sub_resource type=\"BoxShape3D\" id=\"solid\"]\nsize = Vector3(12, 1, 12)\n",
    );
    for (file, text) in [
        ("agent.tres", AGENT),
        ("solid.tscn", &solid),
        ("flat.tscn", FLAT),
    ] {
        fs::write(game.project.join(file), text)?;
    }
    let scene = "res://solid.tscn";
    let node = String::from;
    game.refused(
        scene,
        bake(".", None),
        &Refusal::NotRegion { node: node(".") },
    )?;
    let bare = Refusal::NothingBaked { node: node("Bare") };
    game.refused(scene, bake("Bare", None), &bare)?;
    let flat = Some(vec![[0.0, 0.0], [9.0, 0.0], [0.0, 9.0]]);
    let not_flat = Refusal::NoOutline {
        node: node("Region"),
    };
    game.refused(scene, bake("Region", flat), &not_flat)?;

    let proposal = game.compose(scene, &[bake("Region", None), bake("Filed", None)])?;
    let text = game.publish(&proposal)?;
    let kept = text
        .matches("[sub_resource type=\"NavigationMesh\"")
        .count();
    assert_eq!(kept, 2, "{text}");
    assert_eq!(
        text.matches("vertices = PackedVector3Array(").count(),
        2,
        "{text}"
    );
    assert_eq!(
        text.matches("navigation_mesh = SubResource(").count(),
        2,
        "{text}"
    );
    // The settings of the file the region held went with the copy, and the file stays.
    assert!(text.contains("agent_radius = 1.0"), "{text}");
    assert!(!text.contains("agent.tres"), "{text}");
    assert_eq!(fs::read_to_string(game.project.join("agent.tres"))?, AGENT);
    assert!(!game.project.join("solid.res").exists());

    let area = "res://flat.tscn";
    let nothing = Refusal::NothingBaked { node: node("Area") };
    game.refused(area, bake("Area", None), &nothing)?;
    let square = vec![[0.0, 0.0], [500.0, 0.0], [500.0, 500.0], [0.0, 500.0]];
    let proposal = game.compose(area, &[bake("Area", Some(square))])?;
    let text = game.publish(&proposal)?;
    assert!(
        text.contains("[sub_resource type=\"NavigationPolygon\""),
        "{text}"
    );
    assert!(text.contains("navigation_polygon = SubResource("), "{text}");
    assert!(text.contains("outlines = "), "{text}");
    Ok(())
}

#[test]
fn a_way_is_found_across_a_baked_mesh_and_not_across_a_gap() -> Outcome {
    let game = Game::new("compose-route")?;
    for (file, text) in [
        ("apart.tscn", APART),
        ("flat.tscn", FLAT),
        ("door.tscn", DOOR),
    ] {
        fs::write(game.project.join(file), text)?;
    }
    let scene = "res://apart.tscn";
    let node = String::from;
    let start = Waypoint::Node(node("Start"));
    game.publish(&game.compose(scene, &[bake("Region", None)])?)?;

    let across = Waypoint::Point(vec![3.0, 1.0, 0.0]);
    let near = way(&game, scene, (&start, &across))?;
    assert!(near.reaches, "{near:?}");
    assert!((near.length - 6.0).abs() < 0.5, "{near:?}");
    assert!(near.from_off < 1.5 && near.to_off < 1.5, "{near:?}");

    let beyond = Waypoint::Point(vec![30.0, 1.0, 0.0]);
    let far = way(&game, scene, (&start, &beyond))?;
    assert!(!far.reaches, "{far:?}");
    let ended = far.points.last().and_then(|end| end.first().copied());
    assert!(ended.is_some_and(|x| x < 6.0), "{far:?}");

    let gone = Waypoint::Node(node("Gone"));
    let missing = Refusal::Missing { node: node("Gone") };
    refused(&game, scene, (&gone, &across), &missing);
    let plain = Waypoint::Node(node("Plain"));
    let unplaced = Refusal::NotAPlace {
        node: node("Plain"),
    };
    refused(&game, scene, (&start, &plain), &unplaced);
    let flat = Waypoint::Point(vec![1.0, 2.0]);
    let flattened = Refusal::NotAPlace {
        node: node("a point of 2 numbers"),
    };
    refused(&game, scene, (&start, &flat), &flattened);
    let bare = Refusal::NoRegion { node: node(".") };
    let door = "res://door.tscn";
    refused(&game, door, (&across, &across), &bare);

    let area = "res://flat.tscn";
    let square = vec![[0.0, 0.0], [500.0, 0.0], [500.0, 500.0], [0.0, 500.0]];
    game.publish(&game.compose(area, &[bake("Area", Some(square))])?)?;
    let ends = [[50.0, 50.0], [450.0, 450.0]].map(|end| Waypoint::Point(end.to_vec()));
    let [from, to] = &ends;
    let found = way(&game, area, (from, to))?;
    assert!(found.reaches, "{found:?}");
    assert!((found.length - 565.7).abs() < 2.0, "{found:?}");
    Ok(())
}
