//! A class that was built and not published is composed: a compiled class is placed at once.

use super::{Game, Outcome};
use crate::support::Fixture;
use builder::{Profile, SceneEdit, Store};
use compiler::{Input, compile};
use std::fs;
use std::sync::atomic::AtomicBool;

#[test]
fn a_class_that_is_built_and_not_published_is_composed() -> Outcome {
    let game = Game::new("compose-built")?;
    // A disposable project the engine is started for has a scene to start.
    fs::write(
        game.project.join("project.godot"),
        "config_version=5\n\n[application]\n\nconfig/name=\"built\"\nrun/main_scene=\"res://top.tscn\"\n",
    )?;
    let store = Store::open(&game.state.join("build"))?
        .with_engine(game.engine.clone())
        .with_project(&game.project);
    let mut fixture = Fixture::new(96)?;
    fixture.class("Lamp")?;
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;

    let edit = SceneEdit::Add {
        parent: ".".into(),
        name: "Light".into(),
        class: "Lamp".into(),
    };
    let proposal = game.compose("res://top.tscn", std::slice::from_ref(&edit))?;
    let file = proposal.files.first().ok_or("nothing proposed")?;
    let after = String::from_utf8_lossy(&file.after);
    assert!(
        after.contains("[node name=\"Light\" type=\"Lamp\""),
        "{after}"
    );
    // Nothing of the library was put in the project.
    assert!(!game.project.join("frameworks_generated").exists());
    Ok(())
}
