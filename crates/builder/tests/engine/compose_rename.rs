//! A renamed clip keeps what names it: the player's autoplay, blend times and next
//! animations, the AnimationTree nodes and the playback tracks of the scene, as a rename of
//! an animation asset does in Unreal.

use super::prepared;
use crate::support::Outcome;
use builder::{Refusal, SceneEdit};
use std::fs;

/// Two players hold a clip `idle`; one state machine is shared by a tree of each.
const STAGE: &str = r#"[gd_scene format=3]

[sub_resource type="Animation" id="idle"]

[sub_resource type="Animation" id="walk"]

[sub_resource type="Animation" id="drive"]
tracks/0/type = "animation"
tracks/0/imported = false
tracks/0/enabled = true
tracks/0/path = NodePath("AnimationPlayer")
tracks/0/interp = 1
tracks/0/loop_wrap = true
tracks/0/keys = {
"clips": PackedStringArray("idle"),
"times": PackedFloat32Array(0)
}

[sub_resource type="AnimationLibrary" id="clips"]
_data = {
&"idle": SubResource("idle"),
&"walk": SubResource("walk")
}

[sub_resource type="AnimationLibrary" id="others"]
_data = {
&"drive": SubResource("drive"),
&"idle": SubResource("idle")
}

[sub_resource type="AnimationNodeAnimation" id="nested"]
animation = &"idle"

[sub_resource type="AnimationNodeBlendTree" id="tree"]
nodes/inner/node = SubResource("nested")
nodes/inner/position = Vector2(0, 0)

[sub_resource type="AnimationNodeAnimation" id="resting"]
animation = &"idle"

[sub_resource type="AnimationNodeAnimation" id="walking"]
animation = &"walk"

[sub_resource type="AnimationNodeStateMachine" id="states"]
states/Idle/node = SubResource("resting")
states/Nested/node = SubResource("tree")
states/Walk/node = SubResource("walking")

[node name="Stage" type="Node3D"]

[node name="AnimationPlayer" type="AnimationPlayer" parent="."]
libraries/ = SubResource("clips")
autoplay = &"idle"
blend_times = [&"idle", &"walk", 0.25, &"walk", &"idle", 0.5]
next/idle = &"walk"
next/walk = &"idle"

[node name="Tree" type="AnimationTree" parent="."]
tree_root = SubResource("states")
anim_player = NodePath("../AnimationPlayer")

[node name="Other" type="AnimationPlayer" parent="."]
libraries/ = SubResource("others")

[node name="OtherTree" type="AnimationTree" parent="."]
tree_root = SubResource("states")
anim_player = NodePath("../Other")
"#;

const CHILD: &str = r#"[gd_scene format=3]

[ext_resource type="PackedScene" path="res://stage.tscn" id="1"]

[node name="Stage" instance=ExtResource("1")]
"#;

fn renamed(from: &str, to: &str) -> SceneEdit {
    SceneEdit::RenameAnimation {
        node: "AnimationPlayer".into(),
        animation: from.into(),
        name: to.into(),
    }
}

/// The lines of the node `name` in a scene's text.
fn block<'a>(text: &'a str, name: &str) -> &'a str {
    let header = ["[node name=\"", name, "\""].concat();
    let from = text.find(&header).map_or("", |at| &text[at..]);
    from.split("\n\n").next().map_or("", |held| held)
}

#[test]
fn a_renamed_clip_is_followed_by_what_names_it() -> Outcome {
    let game = prepared("compose-rename-followed")?;
    fs::write(game.project.join("stage.tscn"), STAGE)?;
    let proposal = game.compose("res://stage.tscn", &[renamed("idle", "rest")])?;
    let text = game.publish(&proposal)?;
    let player = block(&text, "AnimationPlayer");
    for held in [
        "autoplay = &\"rest\"",
        "next/rest = &\"walk\"",
        "next/walk = &\"rest\"",
    ] {
        assert!(player.contains(held), "{held}\n{text}");
    }
    let blends = player
        .lines()
        .find(|line| line.starts_with("blend_times"))
        .map_or("", |held| held);
    assert_eq!(blends.matches("\"rest\"").count(), 2, "{text}");
    assert!(!blends.contains("\"idle\""), "{text}");
    assert!(!player.contains("next/idle"), "{text}");
    // The tree of this player names the new clip, in the state and in the nested tree; the
    // tree of the other player keeps the shared machine and the old name.
    assert_eq!(text.matches("animation = &\"rest\"").count(), 2, "{text}");
    assert_eq!(text.matches("animation = &\"idle\"").count(), 2, "{text}");
    assert_eq!(text.matches("animation = &\"walk\"").count(), 2, "{text}");
    let root = |name: &str| {
        let held = block(&text, name);
        let line = held.lines().find(|line| line.starts_with("tree_root"));
        line.map(str::to_owned)
    };
    assert!(root("Tree") != root("OtherTree"), "{text}");
    // The track that plays the clip of this player from the other one.
    assert!(text.contains("PackedStringArray(\"rest\")"), "{text}");
    Ok(())
}

#[test]
fn an_inherited_scene_renames_without_touching_its_base() -> Outcome {
    let game = prepared("compose-rename-inherited")?;
    fs::write(game.project.join("child.tscn"), CHILD)?;
    // A child cannot take back a blend time of its base.
    fs::write(game.project.join("stage.tscn"), STAGE)?;
    let expected = Refusal::Referenced {
        by: "AnimationPlayer".into(),
        property: "blend_times".into(),
        path: "idle".into(),
    };
    game.refused("res://child.tscn", renamed("idle", "rest"), &expected)?;
    let lines = STAGE
        .lines()
        .filter(|line| !line.starts_with("blend_times"));
    let base = lines.collect::<Vec<_>>().join("\n");
    fs::write(game.project.join("stage.tscn"), &base)?;
    let proposal = game.compose("res://child.tscn", &[renamed("idle", "rest")])?;
    let text = game.publish(&proposal)?;
    assert!(text.contains("animation = &\"rest\""), "{text}");
    assert!(text.contains("autoplay = &\"rest\""), "{text}");
    assert_eq!(fs::read_to_string(game.project.join("stage.tscn"))?, base);
    Ok(())
}

#[test]
fn a_clip_named_by_a_tree_in_a_file_is_not_renamed() -> Outcome {
    let game = prepared("compose-rename-shared")?;
    let held = "[gd_resource type=\"AnimationNodeAnimation\" format=3]\n\n[resource]\nanimation = &\"idle\"\n";
    fs::write(game.project.join("held.tres"), held)?;
    let stage = "[gd_scene format=3]\n\n[ext_resource type=\"AnimationNodeAnimation\" path=\"res://held.tres\" id=\"1\"]\n\n[sub_resource type=\"Animation\" id=\"idle\"]\n\n[sub_resource type=\"AnimationLibrary\" id=\"clips\"]\n_data = {\n&\"idle\": SubResource(\"idle\")\n}\n\n[node name=\"Stage\" type=\"Node3D\"]\n\n[node name=\"AnimationPlayer\" type=\"AnimationPlayer\" parent=\".\"]\nlibraries/ = SubResource(\"clips\")\n\n[node name=\"Tree\" type=\"AnimationTree\" parent=\".\"]\ntree_root = ExtResource(\"1\")\nanim_player = NodePath(\"../AnimationPlayer\")\n";
    fs::write(game.project.join("stage.tscn"), stage)?;
    let expected = Refusal::Referenced {
        by: "Tree".into(),
        property: "tree_root".into(),
        path: "res://held.tres".into(),
    };
    game.refused("res://stage.tscn", renamed("idle", "rest"), &expected)
}
