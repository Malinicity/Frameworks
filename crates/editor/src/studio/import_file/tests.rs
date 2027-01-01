use super::{Form, Outcome, bring_in};
use crate::storage::Base;
use std::fs;
use std::path::Path;

/// A project, and a picture outside it.
fn places(name: &str) -> std::io::Result<std::path::PathBuf> {
    let folder = std::env::temp_dir().join(["frameworks-import-file-", name].concat());
    fs::create_dir_all(folder.join("project"))?;
    fs::write(folder.join("project/project.godot"), "config_version=5\n")?;
    fs::write(folder.join("flame.png"), b"\x89PNG\r\n\x1a\nflame")?;
    Ok(folder)
}

#[test]
fn a_file_that_is_there_is_replaced_only_after_it_was_said() -> Result<(), String> {
    let said = |error: std::io::Error| error.to_string();
    let folder = places("replace").map_err(said)?;
    let project = folder.join("project");
    fs::write(project.join("flame.png"), "mine").map_err(said)?;
    let source = folder.join("flame.png");
    // No engine of that name: a file that is there is said before it counts.
    let places = (
        folder.as_path(),
        Path::new("no-engine.exe"),
        project.as_path(),
    );
    let asked = (source.as_path(), "res://flame.png");
    let held = Outcome::Holds(Base::of(b"mine"));
    assert_eq!(bring_in(None, places, asked, None)?, held);
    // What was agreed to was another file than the one that is there now.
    let stale = Some(Base::of(b"other"));
    assert_eq!(bring_in(None, places, asked, stale)?, held);
    // Agreed to, it is written and then put back: the engine cannot run.
    assert!(bring_in(None, places, asked, Some(Base::of(b"mine"))).is_err());
    let kept = fs::read(project.join("flame.png")).map_err(said)?;
    assert_eq!(kept, b"mine");
    fs::remove_dir_all(&folder).map_err(said)
}

#[test]
fn the_form_names_the_file_in_the_root_of_the_project() -> Result<(), String> {
    let source = Path::new("C:/art/hit.wav");
    let mut form = Form::chosen(Path::new("C:/game"), source);
    assert_eq!(form.destination, "res://hit.wav");
    assert_eq!(form.source, source);
    form.ended(Ok(Outcome::Holds(Base::of(b"held"))));
    assert_eq!(form.replacing, Some(Base::of(b"held")));
    // Another place was not looked at.
    form.name("res://audio/hit.wav".to_owned());
    assert_eq!(form.replacing, None);
    assert_eq!(form.note, None);
    Ok(())
}
