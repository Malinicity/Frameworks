//! Packed arrays, and the resources a composed scene holds of its own.

use super::{Game, held, prepared, reset, set};
use crate::support::{Made, Outcome};
use builder::{ComposeError, PropertyValue, Refusal, SceneEdit, ValueKind};
use std::fs;

const SHAPES: &str = "[gd_scene format=3]\n\n[ext_resource type=\"Shape2D\" path=\"res://round.tres\" id=\"1\"]\n\n[node name=\"Stage\" type=\"Node2D\"]\n\n[node name=\"Outline\" type=\"Polygon2D\" parent=\".\"]\n\n[node name=\"Area\" type=\"Area2D\" parent=\".\"]\n\n[node name=\"Shape\" type=\"CollisionShape2D\" parent=\"Area\"]\n\n[node name=\"Shared\" type=\"CollisionShape2D\" parent=\"Area\"]\nshape = ExtResource(\"1\")\n";
const ROUND: &str = "[gd_resource type=\"CircleShape2D\" format=3]\n\n[resource]\nradius = 8.0\n";

fn shapes(name: &str) -> Made<Game> {
    let game = prepared(name)?;
    fs::write(game.project.join("round.tres"), ROUND)?;
    fs::write(game.project.join("stage.tscn"), SHAPES)?;
    Ok(game)
}

#[test]
fn what_a_resource_of_a_resource_holds_is_listed_too() -> Outcome {
    let game = prepared("compose-nested-resource")?;
    let block = "[gd_scene format=3]\n\n[sub_resource type=\"StandardMaterial3D\" id=\"paint\"]\nalbedo_color = Color(1, 0, 0, 1)\n\n[sub_resource type=\"BoxMesh\" id=\"box\"]\nmaterial = SubResource(\"paint\")\n\n[node name=\"Stage\" type=\"Node3D\"]\n\n[node name=\"Block\" type=\"MeshInstance3D\" parent=\".\"]\nmesh = SubResource(\"box\")\n";
    fs::write(game.project.join("block.tscn"), block)?;
    let read = game.inspect("res://block.tscn", &[], "Block")?;
    let (value, inherited, overridden) = held(&read, "mesh:material:albedo_color")?;
    assert_eq!(
        (value, inherited, overridden),
        ("Color(1, 0, 0, 1)", "Color(1, 1, 1, 1)", true)
    );
    Ok(())
}

#[test]
fn packed_arrays_take_a_flat_list_of_numbers() -> Outcome {
    let game = shapes("compose-packed")?;
    let stage = "res://stage.tscn";
    let numbers = |held: &[f64]| PropertyValue::Numbers(held.to_vec());
    let edits = [
        set(
            "Outline",
            "polygon",
            numbers(&[0.0, 8.0, -6.0, -4.0, 6.0, -4.0]),
        ),
        set("Outline", "uv", numbers(&[0.0, 0.0, 1.0, 0.0, 1.0, 1.0])),
        set(
            "Outline",
            "vertex_colors",
            numbers(&[1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0]),
        ),
    ];
    let text = game.publish(&game.compose(stage, &edits)?)?;
    for expected in [
        "polygon = PackedVector2Array(0, 8, -6, -4, 6, -4)",
        "uv = PackedVector2Array(0, 0, 1, 0, 1, 1)",
        "vertex_colors = PackedColorArray(1, 0, 0, 1, 0, 1, 0, 1)",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }
    let read = game.inspect(stage, &[], "Outline")?;
    let kind = read.properties.iter().find(|held| held.name == "polygon");
    assert_eq!(kind.map(|held| &held.kind), Some(&ValueKind::Packed(2)));
    // Half a point is no point.
    let refused = Refusal::BadValue {
        node: "Outline".into(),
        property: "polygon".into(),
    };
    game.refused(stage, set("Outline", "polygon", numbers(&[1.0])), &refused)
}

#[test]
fn a_node_is_given_a_resource_of_its_own_and_what_it_holds_is_set() -> Outcome {
    let game = shapes("compose-own-resource")?;
    let stage = "res://stage.tscn";
    let new = |class: &str| PropertyValue::New(class.into());
    let radius = PropertyValue::Float(32.0);
    let edits = [
        set("Area/Shape", "shape", new("CircleShape2D")),
        set("Area/Shape", "shape:radius", radius),
    ];
    let text = game.publish(&game.compose(stage, &edits)?)?;
    for expected in [
        "[sub_resource type=\"CircleShape2D\"",
        "radius = 32.0",
        "shape = SubResource(",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }
    // The saved one is still of this scene: it is read, set again and put back.
    let read = game.inspect(stage, &[], "Area/Shape")?;
    assert_eq!(held(&read, "shape:radius")?, ("32.0", "10.0", true));
    let shape = read.properties.iter().find(|held| held.name == "shape");
    let creatable = shape.map(|held| held.creatable.clone());
    let creatable = creatable.ok_or("no shape")?;
    assert!(creatable.iter().any(|held| held == "CircleShape2D"));
    assert!(!creatable.iter().any(|held| held == "Shape2D"));
    let wider = set("Area/Shape", "shape:radius", PropertyValue::Int(40));
    let text = game.publish(&game.compose(stage, &[wider])?)?;
    assert!(text.contains("radius = 40.0"), "{text}");
    let text = game.publish(&game.compose(stage, &[reset("Area/Shape", "shape:radius")])?)?;
    assert!(!text.contains("radius"), "{text}");

    let written = fs::read(game.project.join("stage.tscn"))?;
    let not_own = |node: &str| Refusal::NotOwn {
        node: node.into(),
        property: "shape".into(),
    };
    for (edit, expected) in [
        // A resource of a file is changed in its file.
        (
            set("Area/Shared", "shape:radius", PropertyValue::Float(1.0)),
            not_own("Area/Shared"),
        ),
        (
            set("Area/Shape", "shape", new("GDScript")),
            Refusal::NotCreatable {
                class: "GDScript".into(),
            },
        ),
        (
            set("Area/Shape", "shape", new("Shape2D")),
            Refusal::NotCreatable {
                class: "Shape2D".into(),
            },
        ),
        (
            set("Area/Shape", "shape", new("Gradient")),
            Refusal::BadValue {
                node: "Area/Shape".into(),
                property: "shape".into(),
            },
        ),
        (
            set("Area/Shape", "shape:sides", PropertyValue::Int(3)),
            Refusal::NoProperty {
                node: "Area/Shape".into(),
                property: "shape:sides".into(),
            },
        ),
    ] {
        game.refused(stage, edit, &expected)?;
    }
    assert_eq!(fs::read(game.project.join("stage.tscn"))?, written);
    assert_eq!(fs::read(game.project.join("round.tres"))?, ROUND.as_bytes());
    Ok(())
}

/// A texture the engine holds without its pixels would be written empty, losing for good what
/// the scene carries. Here the scene is already so, which the tool reads as it reads one whose
/// pixels were not kept when it was loaded.
#[test]
fn a_scene_holding_a_texture_with_no_pixels_is_not_saved() -> Outcome {
    let game = prepared("compose-empty-texture")?;
    let scene = "[gd_scene format=3]\n\n[sub_resource type=\"PortableCompressedTexture2D\" id=\"t\"]\nsize_override = Vector2(4, 4)\nkeep_compressed_buffer = true\n\n[node name=\"Blank\" type=\"Node2D\"]\n\n[node name=\"A\" type=\"Sprite2D\" parent=\".\"]\ntexture = SubResource(\"t\")\n";
    fs::write(game.project.join("blank.tscn"), scene)?;
    let edit = SceneEdit::Rename {
        node: "A".into(),
        name: "B".into(),
    };
    let done = game.compose("res://blank.tscn", &[edit]);
    assert!(
        matches!(&done, Err(ComposeError::Failed(why)) if why.contains("a texture with no pixels")),
        "{done:?}"
    );
    assert_eq!(fs::read_to_string(game.project.join("blank.tscn"))?, scene);
    Ok(())
}

#[test]
fn what_an_instance_inherits_is_not_changed_through_it() -> Outcome {
    let game = shapes("compose-inherited-resource")?;
    let part = "[gd_scene format=3]\n\n[sub_resource type=\"CircleShape2D\" id=\"a\"]\nradius = 4.0\n\n[node name=\"Part\" type=\"CollisionShape2D\"]\nshape = SubResource(\"a\")\n";
    let whole = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://part.tscn\" id=\"1\"]\n\n[node name=\"Whole\" type=\"Node2D\"]\n\n[node name=\"Part\" parent=\".\" instance=ExtResource(\"1\")]\n";
    fs::write(game.project.join("part.tscn"), part)?;
    fs::write(game.project.join("whole.tscn"), whole)?;
    let refused = Refusal::NotOwn {
        node: "Part".into(),
        property: "shape".into(),
    };
    let edit = set("Part", "shape:radius", PropertyValue::Float(9.0));
    game.refused("res://whole.tscn", edit, &refused)
}
