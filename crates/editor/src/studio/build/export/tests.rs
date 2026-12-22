use super::{CHANGED, Event, NO_PRESET, NO_PROGRAM};
use crate::studio::build::{Msg, project::Folder};
use crate::studio::files::Dialog;
use crate::studio::trust::SAFE_MODE;
use crate::studio::{Message, Studio};
use builder::Profile;
use std::fs;

mod with_engine;

type Outcome = Result<(), Box<dyn std::error::Error>>;

const PRESETS: &str = "[preset.0]\nname=\"Game\"\nplatform=\"Windows Desktop\"\nexport_path=\"out/game.exe\"\n[preset.1]\nname=\"Demo\"\nplatform=\"Windows Desktop\"\nexport_path=\"\"\n";

fn say(desk: &mut Studio, event: Event) {
    drop(desk.update(Message::Build(Msg::Export(event))));
}

#[test]
fn an_export_is_asked_with_the_presets_and_the_place_of_the_project() -> Outcome {
    let dir = std::env::temp_dir().join("frameworks-export-form");
    fs::create_dir_all(dir.join("out"))?;
    fs::write(dir.join("project.godot"), "config_version=5\n")?;
    match fs::remove_file(dir.join("export_presets.cfg")) {
        Ok(()) | Err(_) => {}
    }
    let mut desk = Studio::new().map_err(|error| error.message())?;
    desk.choose_project(Some(dir.clone()));
    desk.allow_project()?;
    say(&mut desk, Event::Ask(Profile::Release));
    assert!(matches!(
        desk.files.dialog,
        Some(Dialog::Notice { message, .. }) if message == NO_PRESET
    ));
    desk.files.dialog = None;

    fs::write(dir.join("export_presets.cfg"), PRESETS)?;
    fs::write(dir.join("out/game.exe"), "a game")?;
    say(&mut desk, Event::Ask(Profile::Release));
    let form = |desk: &Studio| match &desk.files.dialog {
        Some(Dialog::Export(form)) => Ok((**form).clone()),
        _ => Err("no form"),
    };
    let asked = form(&desk)?;
    assert!(asked.replaces && asked.profile == Profile::Release);
    assert_eq!(asked.output, "out/game.exe");
    let folder = Folder::of(&dir).ok_or("no folder")?;
    assert_eq!(asked.target(), folder.path().join("out/game.exe"));

    say(&mut desk, Event::Preset(1));
    say(&mut desk, Event::Start);
    let asked = form(&desk)?;
    assert!(!asked.replaces);
    assert_eq!(asked.error, Some(NO_PROGRAM));
    assert!(!desk.build.building());
    say(&mut desk, Event::Output("new.exe".into()));
    assert!(form(&desk)?.error.is_none());

    // What it says when it ends is kept in Output.
    desk.files.dialog = None;
    say(&mut desk, Event::Done(Err("one\ntwo".into())));
    let said: Vec<_> = desk.build.lines.iter().map(|line| &*line.text).collect();
    assert_eq!(said, ["one", "two"]);
    Ok(())
}

#[test]
fn the_worker_of_an_export_asks_the_grant_and_the_project_file_again() -> Outcome {
    let scratch = crate::storage::tests::Scratch::new()?;
    let dir = scratch.file("game");
    // A library with no documents left: the export itself refuses it.
    fs::create_dir_all(dir.join("frameworks_generated"))?;
    fs::write(dir.join("project.godot"), "config_version=5\n")?;
    fs::write(dir.join("export_presets.cfg"), PRESETS)?;
    let engine = scratch.file("engine.cmd");
    fs::write(&engine, "@exit /b 1\r\n")?;
    let mut desk = Studio::new().map_err(|error| error.message())?;
    desk.build.store = Some(scratch.file("state").join("build"));
    desk.prefs.engine = Some(engine);
    desk.choose_project(Some(dir.clone()));
    desk.allow_project()?;
    say(&mut desk, Event::Ask(Profile::Release));
    let packaging = desk.admit_export().ok_or("nothing was admitted")?;
    let none = "The folder does not hold exactly one ordinary project file.";
    assert_eq!(packaging.run(), Err(String::from(none)));
    fs::write(dir.join("Game.fwks"), "frameworks-project 1\n")?;
    let said = packaging.run().err().ok_or("it was exported")?;
    assert!(said.contains("frameworks_generated folder"), "{said}");
    fs::remove_file(desk.preferences.clone().ok_or("no preferences")?)?;
    assert_eq!(packaging.run(), Err(String::from(SAFE_MODE)));
    Ok(())
}

#[test]
fn an_export_is_neither_asked_nor_started_in_safe_mode() -> Outcome {
    let dir = std::env::temp_dir().join("frameworks-export-safe");
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("project.godot"), "config_version=5\n")?;
    fs::write(dir.join("export_presets.cfg"), PRESETS)?;
    let mut desk = Studio::new().map_err(|error| error.message())?;
    desk.choose_project(Some(dir.clone()));
    say(&mut desk, Event::Ask(Profile::Release));
    assert!(matches!(
        desk.files.dialog,
        Some(Dialog::Notice { message, .. }) if message == SAFE_MODE
    ));

    desk.files.dialog = None;
    desk.allow_project()?;
    say(&mut desk, Event::Ask(Profile::Release));
    let error = |desk: &Studio| match &desk.files.dialog {
        Some(Dialog::Export(form)) => form.error,
        _ => None,
    };
    // Safe Mode while the form is up.
    desk.withhold(true);
    say(&mut desk, Event::Start);
    assert_eq!(error(&desk), Some(SAFE_MODE));
    // The form was asked under other choices.
    desk.withhold(false);
    desk.choose_project(Some(dir));
    say(&mut desk, Event::Start);
    assert_eq!(error(&desk), Some(CHANGED));
    assert!(!desk.build.building());
    Ok(())
}
