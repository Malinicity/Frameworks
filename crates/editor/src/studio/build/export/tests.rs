use super::{Event, NO_PRESET, NO_PROGRAM};
use crate::studio::build::{Msg, project::Folder};
use crate::studio::files::Dialog;
use crate::studio::{Message, Studio};
use builder::Profile;
use std::fs;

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
    desk.prefs.project = Some(dir.clone());
    desk.allow_project();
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
