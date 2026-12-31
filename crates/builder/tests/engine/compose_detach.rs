//! An inherited scene whose inheritance is cleared, as the Scene dock's Clear Inheritance: it
//! holds its own nodes and no longer names the scene it came from, which is not changed.

use super::super::prepared;
use super::MODEL;
use crate::support::Outcome;
use builder::{Refusal, SceneEdit};
use std::fs;
use std::sync::atomic::AtomicBool;

const BELL: &str = r#"[gd_scene format=3]

[node name="Bell" type="Node3D"]

[node name="Hammer" type="Timer" parent="."]

[connection signal="timeout" from="Hammer" to="." method="hide"]
"#;

const BASE: &str = r#"[gd_scene format=3]

[ext_resource type="PackedScene" path="res://bell.tscn" id="1"]

[sub_resource type="BoxShape3D" id="box"]
size = Vector3(2, 2, 2)

[node name="Gate" type="Node3D" groups=["level"]]
process_priority = 3
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 0, 0)
metadata/kind = "gate"

[node name="Zone" type="Area3D" parent="." groups=["doors"]]

[node name="Shape" type="CollisionShape3D" parent="Zone"]
shape = SubResource("box")

[node name="Clock" type="Timer" parent="."]
wait_time = 2.0

[node name="Bell" parent="." instance=ExtResource("1")]

[node name="Hammer" parent="Bell"]
wait_time = 3.0

[connection signal="ready" from="Zone" to="Clock" method="start"]
[connection signal="timeout" from="Clock" to="." method="queue_free"]
[connection signal="ready" from="." to="Bell" method="show"]

[editable path="Bell"]
"#;

/// Inherits the base, so that the scene detached is at the end of a chain.
const MIDDLE: &str = r#"[gd_scene format=3]

[ext_resource type="PackedScene" path="res://base.tscn" id="1"]

[node name="Middle" instance=ExtResource("1")]

[node name="Extra" type="Node" parent="."]
"#;

const CHILD: &str = r#"[gd_scene format=3]

[ext_resource type="PackedScene" path="res://middle.tscn" id="1"]

[node name="Stage" instance=ExtResource("1")]
visible = false

[node name="Clock" parent="."]
wait_time = 5.0

[node name="Mine" type="Node" parent="."]

[connection signal="timeout" from="Clock" to="Mine" method="queue_free"]
"#;

#[test]
fn a_scene_cleared_of_its_inheritance_holds_its_own_nodes() -> Outcome {
    let game = prepared("compose-detach")?;
    for (file, text) in [
        ("bell.tscn", BELL),
        ("base.tscn", BASE),
        ("middle.tscn", MIDDLE),
        ("child.tscn", CHILD),
    ] {
        fs::write(game.project.join(file), text)?;
    }
    builder::import(&game.engine, &game.project, &AtomicBool::new(false))?;
    game.refused(
        "res://base.tscn",
        SceneEdit::ClearInheritance,
        &Refusal::NotInherited,
    )?;

    // Once cleared, later edits of the request take the nodes as the scene's own.
    let edits = [
        SceneEdit::ClearInheritance,
        SceneEdit::Remove {
            node: "Extra".into(),
        },
        SceneEdit::Reset {
            node: ".".into(),
            property: "process_priority".into(),
        },
    ];
    let text = String::from_utf8(
        game.compose("res://child.tscn", &edits)?
            .files
            .first()
            .ok_or("nothing proposed")?
            .after
            .clone(),
    )?;
    for gone in ["name=\"Extra\"", "middle.tscn", "process_priority"] {
        assert!(!text.contains(gone), "{gone}\n{text}");
    }

    let proposal = game.compose("res://child.tscn", &[SceneEdit::ClearInheritance])?;
    // One row, which names the base: nothing the root holds is said to be lost.
    let said: Vec<[&str; 3]> = proposal
        .sets
        .iter()
        .map(|row| [&*row.node, &*row.property, &*row.before])
        .collect();
    assert_eq!(said, [[".", "inherits", "res://middle.tscn"]]);
    let text = game.publish(&proposal)?;
    for held in [
        "[node name=\"Stage\" type=\"Node3D\"",
        "groups=[\"level\"]",
        "metadata/kind = \"gate\"",
        "transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 0, 0)",
        "process_priority = 3",
        "visible = false",
        "[node name=\"Zone\" type=\"Area3D\" parent=\".\"",
        "groups=[\"doors\"]",
        "[node name=\"Shape\" type=\"CollisionShape3D\" parent=\"Zone\"",
        "[sub_resource type=\"BoxShape3D\"",
        "size = Vector3(2, 2, 2)",
        "wait_time = 5.0",
        "[node name=\"Extra\" type=\"Node\" parent=\".\"",
        "[node name=\"Mine\" type=\"Node\" parent=\".\"",
        // The instance stays one, with what was overridden inside it.
        "path=\"res://bell.tscn\"",
        "[node name=\"Bell\" parent=\".\"",
        "wait_time = 3.0",
        "[editable path=\"Bell\"]",
        "[connection signal=\"ready\" from=\"Zone\" to=\"Clock\" method=\"start\"",
        "[connection signal=\"timeout\" from=\"Clock\" to=\".\" method=\"queue_free\"",
        "[connection signal=\"ready\" from=\".\" to=\"Bell\" method=\"show\"",
        "[connection signal=\"timeout\" from=\"Clock\" to=\"Mine\" method=\"queue_free\"",
    ] {
        assert!(text.contains(held), "{held}\n{text}");
    }
    for gone in [
        "base.tscn",
        "middle.tscn",
        "wait_time = 2.0",
        "method=\"hide\"",
    ] {
        assert!(!text.contains(gone), "{gone}\n{text}");
    }
    assert_eq!(fs::read_to_string(game.project.join("base.tscn"))?, BASE);
    assert_eq!(
        fs::read_to_string(game.project.join("middle.tscn"))?,
        MIDDLE
    );

    game.refused(
        "res://child.tscn",
        SceneEdit::ClearInheritance,
        &Refusal::NotInherited,
    )
}

/// Its class is one of a library of the game, not of the engine.
const ROOTED: &str = r#"[gd_scene format=3]

[sub_resource type="BoxShape3D" id="box"]
size = Vector3(3, 3, 3)

[node name="Rooted" type="ExportedRoot" node_paths=PackedStringArray("aim")]
health = 25
title = "base"
aim = NodePath("Aim")
shape = SubResource("box")

[node name="Aim" type="Node3D" parent="."]
"#;

const HEIRED: &str = r#"[gd_scene format=3]

[ext_resource type="PackedScene" path="res://rooted.tscn" id="1"]

[node name="Heir" instance=ExtResource("1")]
title = "mine"
"#;

#[test]
fn a_root_of_a_class_of_the_game_keeps_its_exported_values() -> Outcome {
    let game = prepared("compose-detach-exported")?;
    crate::fixtures::place(&game.project)?;
    fs::write(game.project.join("rooted.tscn"), ROOTED)?;
    fs::write(game.project.join("heir.tscn"), HEIRED)?;
    builder::import(&game.engine, &game.project, &AtomicBool::new(false))?;
    let proposal = game.compose("res://heir.tscn", &[SceneEdit::ClearInheritance])?;
    assert_eq!(proposal.sets.len(), 1, "{:?}", proposal.sets);
    let text = game.publish(&proposal)?;
    for held in [
        "[node name=\"Heir\" type=\"ExportedRoot\"",
        "node_paths=PackedStringArray(\"aim\")",
        "health = 25",
        "title = \"mine\"",
        "aim = NodePath(\"Aim\")",
        "[sub_resource type=\"BoxShape3D\"",
        "size = Vector3(3, 3, 3)",
        "shape = SubResource(",
    ] {
        assert!(text.contains(held), "{held}\n{text}");
    }
    assert!(!text.contains("rooted.tscn"), "{text}");
    Ok(())
}

/// A node of this part is reached as `%Arm`, a name one node of a scene can have.
const PIECE: &str = "[gd_scene format=3]\n\n[node name=\"Piece\" type=\"Node3D\"]\n\n[node name=\"Arm\" type=\"Node3D\" parent=\".\"]\nunique_name_in_owner = true\n";
const PAIR: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://piece.tscn\" id=\"1\"]\n\n[node name=\"Pair\" type=\"Node3D\"]\n\n[node name=\"Left\" parent=\".\" instance=ExtResource(\"1\")]\n\n[node name=\"Right\" parent=\".\" instance=ExtResource(\"1\")]\n";

#[test]
fn a_unique_name_made_local_that_is_taken_already_is_said() -> Outcome {
    let game = prepared("compose-local-unique")?;
    fs::write(game.project.join("piece.tscn"), PIECE)?;
    fs::write(game.project.join("pair.tscn"), PAIR)?;
    builder::import(&game.engine, &game.project, &AtomicBool::new(false))?;
    let edits = ["Left", "Right"].map(|node| SceneEdit::MakeLocal { node: node.into() });
    let proposal = game.compose("res://pair.tscn", &edits)?;
    let lost: Vec<[&str; 3]> = proposal
        .sets
        .iter()
        .filter(|row| row.property == "unique_name_in_owner")
        .map(|row| [&*row.node, &*row.before, &*row.after])
        .collect();
    assert_eq!(lost, [["Right/Arm", "true", "false"]]);
    let text = game.publish(&proposal)?;
    assert_eq!(text.matches("unique_name_in_owner = true").count(), 1);
    Ok(())
}

#[test]
fn a_scene_cleared_of_an_imported_model_no_longer_names_it() -> Outcome {
    let game = prepared("compose-detach-model")?;
    fs::write(game.project.join("model.gltf"), MODEL)?;
    fs::write(
        game.project.join("child.tscn"),
        "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://model.gltf\" \
         id=\"1\"]\n\n[node name=\"Stage\" instance=ExtResource(\"1\")]\n",
    )?;
    builder::import(&game.engine, &game.project, &AtomicBool::new(false))?;
    let proposal = game.compose("res://child.tscn", &[SceneEdit::ClearInheritance])?;
    let text = game.publish(&proposal)?;
    for held in [
        "[node name=\"Body\" type=\"MeshInstance3D\" parent=\".\"",
        "[sub_resource type=\"ArrayMesh\"",
    ] {
        assert!(text.contains(held), "{held}\n{text}");
    }
    for gone in ["model.gltf", ".godot/"] {
        assert!(!text.contains(gone), "{gone}\n{text}");
    }
    // Without the model the scene still loads whole.
    for file in ["model.gltf", "model.gltf.import"] {
        fs::remove_file(game.project.join(file))?;
    }
    let renamed = SceneEdit::Rename {
        node: "Body".into(),
        name: "Shell".into(),
    };
    let again = game.compose("res://child.tscn", &[renamed])?;
    let text = game.publish(&again)?;
    assert!(text.contains("[sub_resource type=\"ArrayMesh\""), "{text}");
    Ok(())
}
