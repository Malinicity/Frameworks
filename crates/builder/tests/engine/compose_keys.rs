//! A clip keyed on a player of a composed scene: a property of a node and a bone of a
//! skeleton, kept in the scene.

use super::prepared;
use crate::support::Outcome;
use builder::{Clip, PropertyValue, SceneEdit, Track};
use std::fs;

const STAGE: &str = r#"[gd_scene format=3]

[node name="Stage" type="Node3D"]

[node name="Model" type="Node3D" parent="."]

[node name="Skeleton" type="Skeleton3D" parent="."]
bones/0/name = "Hips"
bones/0/parent = -1
bones/0/rest = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0)

[node name="AnimationPlayer" type="AnimationPlayer" parent="."]
"#;

fn turned(node: &str, bone: Option<&str>) -> Track {
    Track {
        node: node.into(),
        bone: bone.map(Into::into),
        property: "rotation".into(),
        keys: vec![
            (0.0, PropertyValue::Numbers(vec![0.0, 0.0, 0.0])),
            (1.2, PropertyValue::Numbers(vec![1.57, 0.0, 0.0])),
        ],
    }
}

fn keyed(name: &str, tracks: Vec<Track>) -> SceneEdit {
    SceneEdit::Key(Clip {
        player: "AnimationPlayer".into(),
        name: name.into(),
        length: Some(1.2),
        looping: None,
        tracks,
        calls: Vec::new(),
        keep: false,
    })
}

#[test]
fn a_clip_keyed_on_a_player_is_kept_in_the_scene() -> Outcome {
    let game = prepared("compose-keys")?;
    fs::write(game.project.join("stage.tscn"), STAGE)?;
    let edits = [
        keyed("death", vec![turned("Model", None)]),
        keyed("fall", vec![turned("Skeleton", Some("Hips"))]),
    ];
    let proposal = game.compose("res://stage.tscn", &edits)?;
    // Each row says every clip the player holds, before and after: none is lost.
    let rows = proposal.sets.iter();
    let rows: Vec<(&str, &str)> = rows
        .map(|row| (row.before.as_str(), row.after.as_str()))
        .collect();
    assert_eq!(rows, [("", "death"), ("death", "death, fall")]);
    let text = game.publish(&proposal)?;
    assert!(!text.contains("ext_resource"), "{text}");
    for held in [
        "&\"death\"",
        "&\"fall\"",
        "NodePath(\"Model:rotation\")",
        "NodePath(\"Skeleton:Hips\")",
        "type = \"rotation_3d\"",
    ] {
        assert!(text.contains(held), "{held}\n{text}");
    }
    assert_eq!(text.matches("type=\"Animation\"").count(), 2, "{text}");
    Ok(())
}

/// A value that cannot be blended is stepped to, as the Animation panel keys it.
#[test]
fn a_track_of_a_value_that_cannot_be_blended_is_discrete() -> Outcome {
    let game = prepared("compose-keys-discrete")?;
    fs::write(game.project.join("stage.tscn"), STAGE)?;
    let shown = Track {
        node: "Model".into(),
        bone: None,
        property: "visible".into(),
        keys: vec![
            (0.0, PropertyValue::Bool(true)),
            (1.2, PropertyValue::Bool(false)),
        ],
    };
    let edits = [keyed("blink", vec![shown, turned("Model", None)])];
    let proposal = game.compose("res://stage.tscn", &edits)?;
    let text = game.publish(&proposal)?;
    // Update mode 1 is discrete; the rotation stays continuous, which is 0.
    assert_eq!(text.matches("\"update\": 1").count(), 1, "{text}");
    assert_eq!(text.matches("\"update\": 0").count(), 1, "{text}");
    Ok(())
}
