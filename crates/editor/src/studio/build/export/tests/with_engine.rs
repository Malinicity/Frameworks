//! Needs the engine and its export templates, under `target/templates` or
//! where `FRAMEWORKS_AOT_TEMPLATES` says. `cargo xtask visual` leaves it out.

use super::{Outcome, say};
use crate::studio::app::Sources;
use crate::studio::build::export::Event;
use crate::studio::files::{Action, Dialog};
use crate::studio::welcome::{Msg, Request};
use crate::studio::{Message, Studio};
use builder::Profile;
use std::fs;
use std::path::{Path, PathBuf};

const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"Graphless\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Main\" type=\"Node\"]\n";
const EXTENSION: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = \"4.8\"\n\n[libraries]\nwindows.release.x86_64 = \"res://bin/mine.dll\"\n";
/// The engine copied into `folder` as a self-contained installation. Godot
/// keeps one documentation cache per installation, and crashes on leaving when
/// another test's engine is writing the one it reads.
fn own_engine(folder: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let shared = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let engine = folder.join("godot.exe");
    fs::create_dir_all(folder)?;
    fs::copy(shared, &engine)?;
    fs::write(folder.join("._sc_"), "")?;
    Ok(engine)
}

/// The export checks that this is what the game holds; nothing loads it here.
const LIBRARY: &str = "built by the author";
const PRESET: &str = include_str!("../../../../../../builder/tests/export/export_presets.cfg");

fn hub(studio: &mut Studio, message: Msg) {
    drop(studio.update(Message::File(Action::Hub(message))));
    studio.deliver();
}

#[test]
fn a_project_without_documents_exports_the_libraries_it_declares() -> Outcome {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let templates = std::env::var_os("FRAMEWORKS_AOT_TEMPLATES");
    let templates = templates.map_or_else(|| repository.join("target/templates"), PathBuf::from);
    let template = std::path::absolute(templates.join("windows_release_x86_64.exe"))?;
    let template = template.to_string_lossy().replace('\\', "/");
    let root = std::path::absolute(repository.join("target/editor-graphless"))?;
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    let [game, out] = ["game", "out"].map(|name| root.join(name));
    fs::create_dir_all(game.join("bin"))?;
    fs::create_dir_all(&out)?;
    let chosen = ["custom_template/release=\"", &template, "\""].concat();
    let preset = PRESET.replace("custom_template/release=\"\"", &chosen);
    for (name, text) in [
        ("project.godot", SETTINGS),
        ("main.tscn", SCENE),
        ("Game.fwks", "frameworks-project 1\n"),
        ("mine.gdextension", EXTENSION),
        ("bin/mine.dll", LIBRARY),
        ("export_presets.cfg", &preset),
    ] {
        fs::write(game.join(name), text)?;
    }

    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.build.store = Some(root.join("state").join("build"));
    drop(studio.start_from(Sources {
        preferences: Some(root.join("state").join("preferences.txt")),
        folder: Some(root.clone()),
        drafts: Some(root.join("state").join("recovery")),
        projects: Some(root.join("state").join("projects.txt")),
        named: None,
        asked: None,
    }));
    studio.deliver();
    hub(&mut studio, Msg::Ask(Request::OpenFolder(game.clone())));
    hub(&mut studio, Msg::TrustAndOpen);
    assert!(studio.hub.graphless().is_some(), "{}", studio.status);
    // The project file alone starts nothing.
    assert!(!studio.build.building() && !studio.run.waiting() && !studio.run.active());

    studio.prefs.engine = Some(own_engine(&root.join("engine"))?);
    say(&mut studio, Event::Ask(Profile::Release));
    let program = out.join("game.exe").to_string_lossy().into_owned();
    say(&mut studio, Event::Output(program));
    let Some(packaging) = studio.admit_export() else {
        let why = match &studio.files.dialog {
            Some(Dialog::Export(form)) => form.error,
            _ => None,
        };
        return Err(why.map_or(studio.status, |why| why).into());
    };
    let said = packaging.run()?;
    assert!(said.contains("it holds no library of Frameworks"), "{said}");
    assert!(out.join("game.exe").is_file());
    assert_eq!(fs::read_to_string(out.join("mine.dll"))?, LIBRARY);
    // Nothing was made up for it: no document and no generated library.
    assert!(!game.join("frameworks_generated").exists());
    for entry in fs::read_dir(&game)? {
        let path = entry?.path();
        assert!(path.extension().is_none_or(|held| held != "fwdoc"));
    }
    Ok(())
}
