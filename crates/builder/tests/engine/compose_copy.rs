//! A property of one node is given the value it has on another, as the Inspector's Copy Value
//! and Paste Value: painted cells move to a layer of an instanced scene that holds the tile
//! set, and the layer they were on goes.

use super::super::Game;
use super::{prepared, set};
use crate::support::{Made, Outcome};
use builder::{PropertyValue, Refusal, SceneEdit};
use std::fs;

const FILL: &str =
    "[gd_resource type=\"GradientTexture2D\" format=3]\n\n[resource]\nwidth = 16\nheight = 16\n";
const TILES: &str = "[gd_resource type=\"TileSet\" format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://fill.tres\" id=\"1\"]\n\n[sub_resource type=\"TileSetAtlasSource\" id=\"ground\"]\ntexture = ExtResource(\"1\")\n0:0/0 = 0\n\n[resource]\nsources/0 = SubResource(\"ground\")\n";
const LAYER: &str = "[gd_scene format=3]\n\n[ext_resource type=\"TileSet\" path=\"res://tiles.tres\" id=\"1\"]\n\n[node name=\"Layer\" type=\"TileMapLayer\"]\ntile_set = ExtResource(\"1\")\n";
const MAP: &str = "[gd_scene format=3]\n\n[ext_resource type=\"TileSet\" path=\"res://tiles.tres\" id=\"1\"]\n\n[node name=\"Map\" type=\"Node2D\"]\n\n[node name=\"Old\" type=\"TileMapLayer\" parent=\".\"]\ntile_set = ExtResource(\"1\")\n\n[node name=\"Mark\" type=\"Node2D\" parent=\".\"]\n";

fn map(name: &str) -> Made<Game> {
    let game = prepared(name)?;
    for (file, text) in [
        ("fill.tres", FILL),
        ("tiles.tres", TILES),
        ("layer.tscn", LAYER),
        ("map.tscn", MAP),
    ] {
        fs::write(game.project.join(file), text)?;
    }
    Ok(game)
}

fn copy(from: &str, node: &str, property: &str) -> SceneEdit {
    SceneEdit::CopyProperty {
        from: from.into(),
        node: node.into(),
        property: property.into(),
    }
}

fn paint(cells: &[[i32; 6]]) -> SceneEdit {
    SceneEdit::Cells {
        node: "Old".into(),
        cells: cells.to_vec(),
    }
}

/// The line of the text that holds the cells.
fn cells(text: &str) -> Made<String> {
    let found = text.lines().find(|line| line.starts_with("tile_map_data"));
    Ok(found.ok_or(text)?.to_owned())
}

#[test]
fn painted_cells_are_copied_to_a_layer_of_an_instanced_scene() -> Outcome {
    let game = map("compose-copy")?;
    let scene = "res://map.tscn";
    let painted = [paint(&[[0, 0, 0, 0, 0, 0], [3, 2, 0, 0, 0, 0]])];
    let before = cells(&game.publish(&game.compose(scene, &painted)?)?)?;
    let moved = [
        SceneEdit::Instance {
            parent: ".".into(),
            name: "New".into(),
            scene: "res://layer.tscn".into(),
        },
        copy("Old", "New", "tile_map_data"),
        SceneEdit::Remove { node: "Old".into() },
    ];
    let text = game.publish(&game.compose(scene, &moved)?)?;
    assert!(!text.contains("name=\"Old\""), "{text}");
    assert!(text.contains("name=\"New\""), "{text}");
    assert_eq!(cells(&text)?, before, "{text}");
    // The saved scene is read again and what it holds is saved unchanged.
    let shift = set("Mark", "position", PropertyValue::Numbers(vec![1.0, 2.0]));
    let text = game.publish(&game.compose(scene, &[shift])?)?;
    assert_eq!(cells(&text)?, before, "{text}");
    Ok(())
}

#[test]
fn cells_painted_and_erased_in_the_same_request_are_copied() -> Outcome {
    let game = map("compose-copy-erased")?;
    let edits = [
        SceneEdit::Instance {
            parent: ".".into(),
            name: "New".into(),
            scene: "res://layer.tscn".into(),
        },
        paint(&[[0, 0, 0, 0, 0, 0], [3, 2, 0, 0, 0, 0]]),
        paint(&[[3, 2, -1, 0, 0, 0]]),
        copy("Old", "New", "tile_map_data"),
        SceneEdit::Remove { node: "Old".into() },
    ];
    let text = game.publish(&game.compose("res://map.tscn", &edits)?)?;
    cells(&text)?;
    Ok(())
}

#[test]
fn what_cannot_be_copied_is_refused() -> Outcome {
    let game = map("compose-copy-refused")?;
    let scene = "res://map.tscn";
    let missing = Refusal::Missing {
        node: "Gone".into(),
    };
    game.refused(scene, copy("Gone", "Old", "tile_set"), &missing)?;
    game.refused(scene, copy("Old", "Gone", "tile_set"), &missing)?;
    for (from, node) in [("Mark", "Old"), ("Old", "Mark")] {
        let refused = Refusal::NoProperty {
            node: "Mark".into(),
            property: "tile_set".into(),
        };
        game.refused(scene, copy(from, node, "tile_set"), &refused)?;
    }
    // Both nodes have the property and each takes its own type.
    let add = |name: &str, class: &str| SceneEdit::Add {
        parent: ".".into(),
        name: name.into(),
        class: class.into(),
    };
    let edits = [
        add("Near", "RayCast2D"),
        add("Far", "RayCast3D"),
        add("Flat", "CollisionShape2D"),
        add("Solid", "CollisionShape3D"),
        set("Flat", "shape", PropertyValue::New("CircleShape2D".into())),
    ];
    game.publish(&game.compose(scene, &edits)?)?;
    for (from, node, property) in [
        ("Near", "Far", "target_position"),
        ("Flat", "Solid", "shape"),
    ] {
        let refused = Refusal::BadValue {
            node: node.into(),
            property: property.into(),
        };
        game.refused(scene, copy(from, node, property), &refused)?;
    }
    Ok(())
}
