//! What a scene that inherits another one takes of these edits: an override the scene saves, or
//! a refusal.

use super::super::prepared;
use super::{MODEL, MOVING};
use crate::support::Outcome;
use builder::{Clip, PropertyValue, Refusal, SceneEdit, Track};
use std::fs;
use std::sync::atomic::AtomicBool;

const BASE: &str = r#"[gd_scene format=3]

[ext_resource type="PackedScene" path="res://model.gltf" id="1"]

[node name="Stage" type="Node3D"]

[node name="Hero" parent="." instance=ExtResource("1")]

[node name="Body" type="Node3D" parent="."]

[node name="Clips" type="AnimationPlayer" parent="."]
"#;

const CHILD: &str = r#"[gd_scene format=3]

[ext_resource type="PackedScene" path="res://base.tscn" id="1"]

[node name="Stage" instance=ExtResource("1")]
"#;

fn renamed(from: &str, to: &str) -> SceneEdit {
    SceneEdit::RenameAnimation {
        node: "Clips".into(),
        animation: from.into(),
        name: to.into(),
    }
}

/// A scene of the project whose nodes are wired to each other.
const GATE: &str = r#"[gd_scene format=3]

[ext_resource type="PackedScene" path="res://bell.tscn" id="1"]

[node name="Gate" type="Node3D"]

[node name="Zone" type="Area3D" parent="." groups=["doors"]]

[node name="Clock" type="Timer" parent="."]

[node name="Bell" parent="." instance=ExtResource("1")]

[connection signal="ready" from="Zone" to="Clock" method="start"]
[connection signal="timeout" from="Clock" to="." method="queue_free"]
[connection signal="ready" from="Bell/Hammer" to="Bell" method="show"]

[editable path="Bell"]
"#;

/// An instance inside it, wired by its own scene.
const BELL: &str = r#"[gd_scene format=3]

[node name="Bell" type="Node3D"]

[node name="Hammer" type="Timer" parent="."]

[connection signal="timeout" from="Hammer" to="." method="hide"]
"#;

const STAGE: &str = r#"[gd_scene format=3]

[ext_resource type="PackedScene" path="res://gate.tscn" id="1"]

[node name="Stage" type="Node3D"]

[node name="Door" parent="." instance=ExtResource("1")]
"#;

#[test]
fn a_scene_of_the_project_made_local_keeps_its_wires_and_groups() -> Outcome {
    let game = prepared("compose-local-wires")?;
    fs::write(game.project.join("bell.tscn"), BELL)?;
    fs::write(game.project.join("gate.tscn"), GATE)?;
    fs::write(game.project.join("stage.tscn"), STAGE)?;
    builder::import(&game.engine, &game.project, &AtomicBool::new(false))?;
    let local = SceneEdit::MakeLocal {
        node: "Door".into(),
    };
    let proposal = game.compose("res://stage.tscn", &[local])?;
    let text = game.publish(&proposal)?;
    for held in [
        "[node name=\"Zone\" type=\"Area3D\" parent=\"Door\"",
        "groups=[\"doors\"]",
        "[connection signal=\"ready\" from=\"Door/Zone\" to=\"Door/Clock\" method=\"start\"",
        "[connection signal=\"timeout\" from=\"Door/Clock\" to=\"Door\" method=\"queue_free\"",
    ] {
        assert!(text.contains(held), "{held}\n{text}");
    }
    assert!(!text.contains("gate.tscn"), "{text}");
    // The inner instance stays one, and its wire stays its scene's.
    assert!(text.contains("path=\"res://bell.tscn\""), "{text}");
    assert!(!text.contains("method=\"hide\""), "{text}");
    // What the gate wired inside the instance it opened is this scene's now.
    for held in [
        "[connection signal=\"ready\" from=\"Door/Bell/Hammer\" to=\"Door/Bell\" method=\"show\"",
        "[editable path=\"Door/Bell\"]",
    ] {
        assert!(text.contains(held), "{held}\n{text}");
    }
    assert_eq!(fs::read_to_string(game.project.join("gate.tscn"))?, GATE);
    Ok(())
}

#[test]
fn an_inherited_scene_overrides_its_clips_and_keeps_its_instances() -> Outcome {
    let game = prepared("compose-inherited-clips")?;
    fs::write(game.project.join("model.gltf"), MODEL)?;
    fs::write(
        game.project.join("walk.gltf"),
        MOVING.replace("CLIP", "walk"),
    )?;
    fs::write(game.project.join("base.tscn"), BASE)?;
    fs::write(game.project.join("child.tscn"), CHILD)?;
    builder::import(&game.engine, &game.project, &AtomicBool::new(false))?;
    let keyed = SceneEdit::Key(Clip {
        player: "Clips".into(),
        name: "mixamo".into(),
        length: Some(1.0),
        looping: None,
        tracks: vec![Track {
            node: "Body".into(),
            bone: None,
            property: "rotation".into(),
            keys: vec![(0.0, PropertyValue::Numbers(vec![0.0, 0.0, 0.0]))],
        }],
        calls: Vec::new(),
        keep: false,
    });
    let proposal = game.compose("res://base.tscn", &[keyed])?;
    let base = game.publish(&proposal)?;

    // The child cannot say that the base's instance is no longer one.
    let local = SceneEdit::MakeLocal {
        node: "Hero".into(),
    };
    let expected = Refusal::Inherited {
        node: "Hero".into(),
    };
    game.refused("res://child.tscn", local, &expected)?;
    // Nor of a node that is no instance, and the root itself: each is inherited.
    for node in ["Body", "."] {
        let local = SceneEdit::MakeLocal { node: node.into() };
        let expected = Refusal::Inherited { node: node.into() };
        game.refused("res://child.tscn", local, &expected)?;
    }

    let gathered = [
        SceneEdit::Instance {
            parent: ".".into(),
            name: "Walk".into(),
            scene: "res://walk.gltf".into(),
        },
        SceneEdit::CopyAnimations {
            from: "Walk/AnimationPlayer".into(),
            node: "Clips".into(),
        },
        SceneEdit::Remove {
            node: "Walk".into(),
        },
    ];
    // Each request reads the file the one before wrote: a name it can rename was saved there.
    for edits in [
        gathered.to_vec(),
        vec![renamed("mixamo", "idle")],
        vec![renamed("walk", "go")],
        vec![renamed("idle", "rest"), renamed("go", "run")],
    ] {
        let proposal = game.compose("res://child.tscn", &edits)?;
        let text = game.publish(&proposal)?;
        assert!(text.contains("path=\"res://base.tscn\""), "{text}");
    }
    let text = fs::read_to_string(game.project.join("child.tscn"))?;
    for held in ["&\"rest\"", "&\"run\""] {
        assert!(text.contains(held), "{held}\n{text}");
    }
    assert_eq!(fs::read_to_string(game.project.join("base.tscn"))?, base);
    Ok(())
}
