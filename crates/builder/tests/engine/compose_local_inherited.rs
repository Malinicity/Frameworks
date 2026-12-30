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
