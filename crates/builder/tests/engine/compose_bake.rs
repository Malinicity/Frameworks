//! A navigation mesh is baked from the nodes of a scene and kept inside it; a file that held
//! the settings of the region is left as it was.

use super::super::Game;
use crate::support::Outcome;
use builder::{Refusal, SceneEdit};
use std::fs;

const AGENT: &str =
    "[gd_resource type=\"NavigationMesh\" format=3]\n\n[resource]\nagent_radius = 1.0\n";
const SOLID: &str = "[gd_scene format=3]\n\n[ext_resource type=\"NavigationMesh\" path=\"res://agent.tres\" id=\"1\"]\n\n[sub_resource type=\"BoxMesh\" id=\"slab\"]\nsize = Vector3(20, 1, 20)\n\n[node name=\"Level\" type=\"Node3D\"]\n\n[node name=\"Region\" type=\"NavigationRegion3D\" parent=\".\"]\n\n[node name=\"Floor\" type=\"MeshInstance3D\" parent=\"Region\"]\nmesh = SubResource(\"slab\")\n\n[node name=\"Filed\" type=\"NavigationRegion3D\" parent=\".\"]\nnavigation_mesh = ExtResource(\"1\")\n\n[node name=\"Ground\" type=\"StaticBody3D\" parent=\"Filed\"]\n\n[node name=\"Shape\" type=\"CollisionShape3D\" parent=\"Filed/Ground\"]\nshape = SubResource(\"solid\")\n\n[node name=\"Bare\" type=\"NavigationRegion3D\" parent=\".\"]\n";
const FLAT: &str = "[gd_scene format=3]\n\n[node name=\"Map\" type=\"Node2D\"]\n\n[node name=\"Area\" type=\"NavigationRegion2D\" parent=\".\"]\n";

fn bake(node: &str, outline: Option<Vec<[f64; 2]>>) -> SceneEdit {
    SceneEdit::BakeNavigation {
        node: node.into(),
        outline,
    }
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
