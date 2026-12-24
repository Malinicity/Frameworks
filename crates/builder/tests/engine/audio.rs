//! What a running game leaves behind when it quits with audio playing.

use crate::support::Outcome;
use std::fs;
use std::process::Command;

/// A player that sounds from the start, with a stream that needs no file.
const SCENE: &str = "[gd_scene format=3]\n\n[sub_resource type=\"AudioStreamGenerator\" id=\"tone\"]\n\n[node name=\"Run\" type=\"AudioStreamPlayer\"]\nstream = SubResource(\"tone\")\nautoplay = true\n";

/// The engine stops its audio thread after it shuts the libraries down, so the
/// generated one gives that thread time to let the playbacks go
/// (godotengine/godot#76745).
#[test]
fn quitting_while_audio_plays_leaves_nothing_behind() -> Outcome {
    let project = crate::installed("audio")?;
    fs::write(
        project.join("project.godot"),
        "config_version=5\n\n[application]\nrun/main_scene=\"res://run.tscn\"\n",
    )?;
    fs::write(project.join("run.tscn"), SCENE)?;
    // Frames are paced so that the audio thread has taken the playback up.
    let out = Command::new(crate::launch::godot()?)
        .args(["--headless", "--verbose", "--max-fps", "60"])
        .args(["--quit-after", "30", "--path"])
        .arg(&project)
        .output()?;
    let said = [out.stdout.as_slice(), &out.stderr].concat();
    let said = String::from_utf8_lossy(&said);
    assert!(out.status.success(), "{said}");
    assert!(!said.contains("ERROR"), "{said}");
    assert!(!said.contains("Leaked instance"), "{said}");
    assert!(!said.contains("still in use"), "{said}");
    Ok(())
}
