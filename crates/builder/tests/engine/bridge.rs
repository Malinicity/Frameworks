//! What an open Godot editor does for the Frameworks editor.

use crate::support::Outcome;
use crate::{launch, repository};
use builder::{Ask, Reply};
use std::fs;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Top\" type=\"Node2D\"]\n\n[node name=\"Eye\" type=\"Camera2D\" parent=\".\"]\n";

/// The editor that is open, ended with the test whatever it finds.
struct Open(Child);

impl Drop for Open {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

#[test]
fn an_open_editor_shows_a_scene_and_says_when_it_cannot() -> Outcome {
    let project = repository().join("target/game-project-bridge");
    launch::clear(&project)?;
    fs::create_dir_all(&project)?;
    launch::prepare(&project, "extends SceneTree\n")?;
    fs::write(project.join("top.tscn"), SCENE)?;
    let scene = "res://top.tscn";
    let show = |scene, class| builder::ask(&project, Ask::Open { scene, class });
    assert_eq!(show(scene, None)?, Reply::Silent, "nothing was added");
    builder::connect(&project)?;
    builder::connect(&project)?;
    let file = project.join("project.godot");
    let mut text = fs::read_to_string(&file)?;
    text.push_str("\n[editor_plugins]\n\nenabled=PackedStringArray(\"res://addons/frameworks_bridge/plugin.cfg\")\n");
    fs::write(&file, text)?;
    let editor = Command::new(launch::godot()?)
        .args(["--headless", "--editor", "--path"])
        .arg(&project)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let _editor = Open(editor);
    let began = Instant::now();
    let mut said = Reply::Silent;
    while said == Reply::Silent && began.elapsed() < Duration::from_secs(60) {
        said = show(scene, Some("Camera2D"))?;
    }
    assert_eq!(said, Reply::Done);
    let gone = show("res://gone.tscn", None)?;
    assert_eq!(
        gone,
        Reply::Refused("The project has no scene res://gone.tscn".into())
    );
    assert_eq!(builder::ask(&project, Ask::Built)?, Reply::Done);
    Ok(())
}
