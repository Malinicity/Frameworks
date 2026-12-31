//! A Debug build writes what the game draws into a window that is on no screen:
//! the named scene, in 3D and with its particles, by the renderer of the project.

use crate::launch::godot;
use crate::support::Outcome;
use crate::{expect, installed, pack, run_with};
use builder::UNSEEN_WINDOW;
use std::ffi::OsString;
use std::fs;
use std::process::Command;
use std::time::Duration;

const PROJECT: &str = "config_version=5\n\n[application]\nrun/main_scene=\"res://main.tscn\"\n\
    run/max_fps=60\n\n[display]\nwindow/size/viewport_width=320\nwindow/size/viewport_height=180\n";

/// What would be seen if the named scene were not the one that runs.
const MAIN: &str = "[gd_scene format=3]\n\n[node name=\"Main\" type=\"ColorRect\"]\n\
    offset_right = 320.0\noffset_bottom = 180.0\ncolor = Color(0, 0, 1, 1)\n";

/// One red particle that stays before a camera.
const EFFECT: &str = r#"[gd_scene format=3]

[sub_resource type="StandardMaterial3D" id="red"]
shading_mode = 0
albedo_color = Color(1, 0, 0, 1)

[sub_resource type="BoxMesh" id="box"]
material = SubResource("red")

[sub_resource type="ParticleProcessMaterial" id="still"]
gravity = Vector3(0, 0, 0)

[node name="Effect" type="Node3D"]

[node name="Camera" type="Camera3D" parent="."]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 3)

[node name="Sparks" type="GPUParticles3D" parent="."]
amount = 1
lifetime = 60.0
process_material = SubResource("still")
draw_pass_1 = SubResource("box")
"#;

#[test]
#[cfg(windows)]
fn a_game_writes_what_it_draws_without_a_window() -> Outcome {
    let project = installed("pictures")?;
    fs::write(project.join("project.godot"), PROJECT)?;
    fs::write(project.join("main.tscn"), MAIN)?;
    fs::write(project.join("effect.tscn"), EFFECT)?;
    let images = project.join("images");
    fs::create_dir(&images)?;
    let mut folder = OsString::from("--frameworks-images=");
    folder.push(&images);
    let mut engine = Command::new(godot()?);
    engine
        .args(UNSEEN_WINDOW)
        .args(["--audio-driver", "Dummy", "--quit-after", "150", "--path"])
        .arg(&project)
        .args(["res://effect.tscn", "--", "--frameworks-input=1000:image"])
        .arg(folder);
    let log = project.join("unseen.log");
    pack::run(&mut engine, &log, Duration::from_secs(120))?;
    let said = fs::read_to_string(&log)?;
    expect(&said, &["[image] 1000 ms 320x180"]);

    let file = images.join("at-1000.png");
    assert!(file.is_file(), "{said}");
    let asked = file.to_string_lossy().replace('\\', "/");
    let seen = run_with(&project, ("pixels", &asked))?;
    // Red where the particle is, the clear color of the engine around it.
    expect(
        &seen,
        &["PIXELS 320x180 middle 1.0,0.0,0.0 corner 0.3,0.3,0.3"],
    );
    Ok(())
}
