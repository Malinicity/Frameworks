//! A resource of a file is made unique: the scene keeps a copy of it and of what it holds
//! inside its file, and goes on naming the files it uses.

use super::super::Game;
use super::{prepared, set};
use crate::support::{Made, Outcome};
use builder::{PropertyValue, Refusal, SceneEdit};
use std::fs;

const FILL: &str =
    "[gd_resource type=\"GradientTexture2D\" format=3]\n\n[resource]\nwidth = 16\nheight = 16\n";
const MOVES: &str = "[gd_resource type=\"AnimationLibrary\" format=3]\n\n[sub_resource type=\"Animation\" id=\"walk\"]\nlength = 2.0\n\n[sub_resource type=\"Animation\" id=\"rest\"]\nlength = 3.0\n\n[resource]\n_data = {\n&\"rest\": SubResource(\"rest\"),\n&\"walk\": SubResource(\"walk\")\n}\n";
const TILES: &str = "[gd_resource type=\"TileSet\" format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://fill.tres\" id=\"1\"]\n\n[sub_resource type=\"TileSetAtlasSource\" id=\"ground\"]\ntexture = ExtResource(\"1\")\n0:0/0 = 0\n0:0/0/physics_layer_0/polygon_0/points = PackedVector2Array(-8, -8, 8, -8, 8, 8)\n\n[resource]\nphysics_layer_0/collision_layer = 1\nsources/0 = SubResource(\"ground\")\n";
const ROUND: &str = "[gd_resource type=\"CircleShape2D\" format=3]\n\n[resource]\nradius = 8.0\n";
const LOOK: &str = "[gd_resource type=\"Theme\" format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://fill.tres\" id=\"1\"]\n\n[sub_resource type=\"StyleBoxFlat\" id=\"box\"]\ncorner_radius_top_left = 5\n\n[resource]\nButton/icons/arrow = ExtResource(\"1\")\nButton/styles/normal = SubResource(\"box\")\n";
const LEVEL: &str = "[gd_scene format=3]\n\n[ext_resource type=\"AnimationLibrary\" path=\"res://moves.tres\" id=\"1\"]\n[ext_resource type=\"TileSet\" path=\"res://tiles.tres\" id=\"2\"]\n[ext_resource type=\"Shape2D\" path=\"res://round.tres\" id=\"3\"]\n[ext_resource type=\"Theme\" path=\"res://look.tres\" id=\"4\"]\n\n[node name=\"Level\" type=\"Node2D\"]\n\n[node name=\"One\" type=\"AnimationPlayer\" parent=\".\"]\nlibraries/ = ExtResource(\"1\")\n\n[node name=\"Two\" type=\"AnimationPlayer\" parent=\".\"]\nlibraries/ = ExtResource(\"1\")\n\n[node name=\"Idle\" type=\"AnimationPlayer\" parent=\".\"]\n\n[node name=\"Ground\" type=\"TileMapLayer\" parent=\".\"]\ntile_set = ExtResource(\"2\")\n\n[node name=\"Left\" type=\"CollisionShape2D\" parent=\".\"]\nshape = ExtResource(\"3\")\n\n[node name=\"Right\" type=\"CollisionShape2D\" parent=\".\"]\nshape = ExtResource(\"3\")\n\n[node name=\"Empty\" type=\"CollisionShape2D\" parent=\".\"]\n\n[node name=\"Hud\" type=\"Control\" parent=\".\"]\ntheme = ExtResource(\"4\")\n";

fn level(name: &str) -> Made<Game> {
    let game = prepared(name)?;
    for (file, text) in [
        ("fill.tres", FILL),
        ("moves.tres", MOVES),
        ("tiles.tres", TILES),
        ("round.tres", ROUND),
        ("look.tres", LOOK),
        ("level.tscn", LEVEL),
    ] {
        fs::write(game.project.join(file), text)?;
    }
    Ok(game)
}

fn unique(node: &str, property: &str) -> SceneEdit {
    SceneEdit::MakeUnique {
        node: node.into(),
        property: property.into(),
    }
}

#[test]
fn a_resource_of_a_file_is_made_unique_with_what_it_holds() -> Outcome {
    let game = level("compose-unique")?;
    let scene = "res://level.tscn";
    let edits = [
        unique("One", "libraries/"),
        unique("Two", "libraries/"),
        unique("Ground", "tile_set"),
        unique("Left", "shape"),
        unique("Right", "shape"),
        unique("Hud", "theme"),
    ];
    let proposal = game.compose(scene, &edits)?;
    // Applying writes what was seen, so the same request says the same bytes again.
    let again = game.compose(scene, &edits)?;
    let bytes = |held: &builder::Proposal| held.files.first().map(|file| file.after.clone());
    assert_eq!(bytes(&proposal), bytes(&again));
    let text = game.publish(&proposal)?;
    for gone in [
        "moves.tres",
        "tiles.tres",
        "round.tres",
        "look.tres",
        ".tres::",
    ] {
        assert!(!text.contains(gone), "{gone}\n{text}");
    }
    assert!(text.contains("path=\"res://fill.tres\""), "{text}");
    for (class, count) in [
        ("AnimationLibrary", 1),
        ("Animation", 2),
        ("TileSet", 1),
        ("TileSetAtlasSource", 1),
        ("CircleShape2D", 1),
        ("Theme", 1),
        ("StyleBoxFlat", 1),
    ] {
        let said = ["[sub_resource type=\"", class, "\""].concat();
        assert_eq!(text.matches(&said).count(), count, "{class}\n{text}");
    }
    for kept in [
        "length = 2.0",
        "length = 3.0",
        "physics_layer_0/collision_layer = 1",
        "0:0/0/physics_layer_0/polygon_0/points = PackedVector2Array(-8, -8, 8, -8, 8, 8)",
        "radius = 8.0",
        "corner_radius_top_left = 5",
    ] {
        assert!(text.contains(kept), "{kept}\n{text}");
    }
    for (file, held) in [
        ("moves.tres", MOVES),
        ("tiles.tres", TILES),
        ("round.tres", ROUND),
        ("look.tres", LOOK),
    ] {
        assert_eq!(
            fs::read(game.project.join(file))?,
            held.as_bytes(),
            "{file}"
        );
    }
    // The copy is the scene's own: what it holds is set here.
    let wider = set("Left", "shape:radius", PropertyValue::Float(9.0));
    let text = game.publish(&game.compose(scene, &[wider])?)?;
    assert!(text.contains("radius = 9.0"), "{text}");
    Ok(())
}

#[test]
fn what_holds_no_resource_is_not_made_unique() -> Outcome {
    let game = level("compose-unique-refused")?;
    for (node, property) in [
        ("Empty", "shape"),
        ("Idle", "libraries/"),
        ("Ground", "position"),
    ] {
        let refused = Refusal::NoResource {
            node: node.into(),
            property: property.into(),
        };
        game.refused("res://level.tscn", unique(node, property), &refused)?;
    }
    let refused = Refusal::NoProperty {
        node: "Ground".into(),
        property: "shape".into(),
    };
    game.refused("res://level.tscn", unique("Ground", "shape"), &refused)
}
