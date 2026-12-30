//! The class of a node changes where it stands, as Change Type of Godot's Scene dock does: what
//! the new class accepts stays, and what it does not is said.

use super::super::Game;
use super::prepared;
use crate::support::{Made, Outcome};
use builder::{Proposal, SceneEdit};
use std::fs;
use std::sync::atomic::AtomicBool;

const STAGE: &str = r#"[gd_scene format=3]

[node name="Stage" type="Node3D"]

[node name="Body" type="CharacterBody3D" parent="." groups=["foes"]]
collision_layer = 4
floor_max_angle = 0.5

[node name="Shape" type="CollisionShape3D" parent="Body"]

[node name="Watch" type="Timer" parent="."]

[node name="Follow" type="RemoteTransform3D" parent="."]
remote_path = NodePath("../Body")

[connection signal="timeout" from="Watch" to="Body" method="set_process" binds= [true]]
[connection signal="timeout" from="Watch" to="Body" method="apply_floor_snap"]
[connection signal="child_entered_tree" from="Body" to="Watch" method="stop"]
"#;

fn stage(name: &str) -> Made<Game> {
    let game = prepared(name)?;
    fs::write(game.project.join("stage.tscn"), STAGE)?;
    builder::import(&game.engine, &game.project, &AtomicBool::new(false))?;
    Ok(game)
}

fn change(game: &Game, node: &str, class: &str) -> Made<Proposal> {
    let edit = SceneEdit::ChangeClass {
        node: node.into(),
        class: class.into(),
    };
    Ok(game.compose("res://stage.tscn", &[edit])?)
}

#[test]
fn a_node_changed_of_class_keeps_what_the_new_class_accepts() -> Outcome {
    let game = stage("compose-class")?;
    let proposal = change(&game, "Body", "StaticBody3D")?;
    let dropped: Vec<&str> = proposal
        .sets
        .iter()
        .filter(|row| row.after.is_empty())
        .map(|row| match row.property.as_str() {
            "connection" => row.before.as_str(),
            property => property,
        })
        .collect();
    for lost in ["floor_max_angle", "timeout -> Body.apply_floor_snap"] {
        assert!(dropped.contains(&lost), "{lost}\n{dropped:?}");
    }
    let text = game.publish(&proposal)?;
    for held in [
        "name=\"Body\" type=\"StaticBody3D\" parent=\".\"",
        "groups=[\"foes\"]",
        "collision_layer = 4",
        "name=\"Shape\" type=\"CollisionShape3D\" parent=\"Body\"",
        "method=\"set_process\" binds= [true]",
        "from=\"Body\" to=\"Watch\" method=\"stop\"",
        "remote_path = NodePath(\"../Body\")",
    ] {
        assert!(text.contains(held), "{held}\n{text}");
    }
    for lost in ["floor_max_angle", "apply_floor_snap"] {
        assert!(!text.contains(lost), "{lost}\n{text}");
    }
    Ok(())
}

#[test]
fn the_root_changes_class_with_its_children() -> Outcome {
    let game = stage("compose-class-root")?;
    let proposal = change(&game, ".", "Node")?;
    let text = game.publish(&proposal)?;
    for held in [
        "name=\"Stage\" type=\"Node\"",
        "name=\"Body\" type=\"CharacterBody3D\" parent=\".\"",
        "name=\"Shape\" type=\"CollisionShape3D\" parent=\"Body\"",
        "method=\"apply_floor_snap\"",
    ] {
        assert!(text.contains(held), "{held}\n{text}");
    }
    Ok(())
}
