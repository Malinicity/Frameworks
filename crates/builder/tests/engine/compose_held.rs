//! What the engine would answer with an error of its own, were it asked: a property made by
//! what a node or resource holds, and a file that was never imported.

use super::{held, prepared, reset, set};
use crate::support::Outcome;
use builder::{PropertyValue, Refusal, SceneEdit};
use std::fs;

/// What make_local leaves of a skinned model: a skin and bones the scene holds itself.
const RIGGED: &str = r#"[gd_scene format=3]

[sub_resource type="Skin" id="skin"]
bind_count = 1
bind/0/name = &""
bind/0/bone = 0
bind/0/pose = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0)

[node name="Rig" type="Skeleton3D"]
bones/0/name = "hip"
bones/0/parent = -1
bones/0/rest = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0)
bones/0/enabled = true
bones/0/position = Vector3(0, 1, 0)
bones/0/rotation = Quaternion(0, 0, 0, 1)
bones/0/scale = Vector3(1, 1, 1)

[node name="Mesh" type="MeshInstance3D" parent="."]
skin = SubResource("skin")
"#;

#[test]
fn what_a_skin_and_a_skeleton_hold_is_inspected_and_has_no_default() -> Outcome {
    let game = prepared("compose-held")?;
    fs::write(game.project.join("rig.tscn"), RIGGED)?;
    let scene = "res://rig.tscn";
    let read = game.inspect(scene, &[], "Mesh")?;
    assert_eq!(held(&read, "skin:bind/0/bone")?, ("0", "none", true));
    // What a new Skin starts with is said as before.
    assert_eq!(held(&read, "skin:bind_count")?, ("1", "0", true));
    let read = game.inspect(scene, &[], ".")?;
    assert_eq!(held(&read, "bones/0/name")?.1, "none");
    for (node, property) in [("Mesh", "skin:bind/0/pose"), (".", "bones/0/name")] {
        let expected = Refusal::Unresettable {
            node: node.into(),
            property: property.into(),
        };
        game.refused(scene, reset(node, property), &expected)?;
    }
    Ok(())
}

#[test]
fn a_file_that_was_never_imported_is_refused_and_named() -> Outcome {
    let game = prepared("compose-unimported")?;
    fs::write(
        game.project.join("model.glb"),
        "never looked at by the engine",
    )?;
    fs::write(game.project.join("paint.png"), "nor this")?;
    fs::write(
        game.project.join("stage.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Stage\" type=\"Node3D\"]\n\n[node name=\"Board\" type=\"Sprite3D\" parent=\".\"]\n",
    )?;
    let instance = SceneEdit::Instance {
        parent: ".".into(),
        name: "Hero".into(),
        scene: "res://model.glb".into(),
    };
    let painted = set(
        "Board",
        "texture",
        PropertyValue::Resource("res://paint.png".into()),
    );
    for (edit, path) in [(instance, "res://model.glb"), (painted, "res://paint.png")] {
        let expected = Refusal::NotImported { path: path.into() };
        let told = expected.to_string();
        assert!(
            told.starts_with(path) && told.ends_with("import it first"),
            "{told}"
        );
        game.refused("res://stage.tscn", edit, &expected)?;
    }
    Ok(())
}
