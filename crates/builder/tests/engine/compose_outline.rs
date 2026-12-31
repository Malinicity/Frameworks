//! An actor is highlighted with the engine's own stencil outline, held by the mesh as an overlay.

use super::Game;
use crate::support::{Made, Outcome};
use builder::{Composition, PropertyValue, SceneEdit, inspect};
use std::fs;
use std::sync::atomic::AtomicBool;

const ACTOR: &str = "[gd_scene format=3]\n\n[node name=\"Actor\" type=\"Node3D\"]\n\n[node name=\"Body\" type=\"MeshInstance3D\" parent=\".\"]\n";

fn set(property: &str, value: PropertyValue) -> SceneEdit {
    SceneEdit::Set {
        node: "Body".into(),
        property: property.into(),
        value,
    }
}

/// A project of the case. `FRAMEWORKS_TEST_PROJECTS` names another folder to make it in.
fn prepared(name: &str) -> Made<Game> {
    let game = match std::env::var_os("FRAMEWORKS_TEST_PROJECTS") {
        None => Game::new(name)?,
        Some(folder) => {
            let folder = std::path::PathBuf::from(folder);
            let project = folder.join(name);
            crate::launch::clear(&project)?;
            fs::create_dir_all(&project)?;
            let held = "config_version=5\n\n[application]\n\nconfig/name=\"compose\"\n";
            fs::write(project.join("project.godot"), held)?;
            Game {
                project,
                state: folder.join([name, "-s"].concat()),
                engine: crate::launch::godot()?,
            }
        }
    };
    fs::write(game.project.join("actor.tscn"), ACTOR)?;
    Ok(game)
}

#[test]
fn a_mesh_takes_an_outline_overlay_of_its_own() -> Outcome {
    let game = prepared("compose-outline")?;
    let edits = [
        set(
            "material_overlay",
            PropertyValue::New("StandardMaterial3D".into()),
        ),
        set("material_overlay:transparency", PropertyValue::Int(1)),
        set("material_overlay:shading_mode", PropertyValue::Int(0)),
        set(
            "material_overlay:albedo_color",
            PropertyValue::Numbers(vec![0.0, 0.0, 0.0, 0.0]),
        ),
        set("material_overlay:stencil_mode", PropertyValue::Int(1)),
        set(
            "material_overlay:stencil_color",
            PropertyValue::Numbers(vec![1.0, 0.0, 0.0, 1.0]),
        ),
        set(
            "material_overlay:stencil_outline_thickness",
            PropertyValue::Float(0.05),
        ),
    ];
    let proposal = game.compose("res://actor.tscn", &edits)?;
    let saved = game.publish(&proposal)?;
    for part in [
        "material_overlay = SubResource(",
        "stencil_mode = 1",
        "stencil_color = Color(1, 0, 0, 1)",
        // The outline itself: the pass the engine makes beside the overlay.
        "next_pass = SubResource(",
        "grow_amount = 0.05",
        "albedo_color = Color(1, 0, 0, 1)",
    ] {
        assert!(saved.contains(part), "{part} in:\n{saved}");
    }
    // The scene reads back as it was saved.
    let request = Composition {
        root: &game.state,
        engine: Some(&game.engine),
        project: &game.project,
        scene: "res://actor.tscn",
        edits: &[],
    };
    let read = inspect(&request, "Body", &AtomicBool::new(false))?;
    let held = read
        .properties
        .iter()
        .find(|held| held.name == "material_overlay");
    assert!(held.is_some_and(|held| held.overridden), "{saved}");
    Ok(())
}
