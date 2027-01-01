mod capacity;
mod input_map;
mod layers;

use super::{Choice, Form, Msg, UNNAMED};
use crate::storage::tests::Scratch;
use crate::studio::files::{Action, Dialog, FileCommand};
use crate::studio::{Command, Message, Studio};
use std::fs;
use std::path::PathBuf;

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The description holds lines that look like the keys that are written.
const SETTINGS: &str = "; Engine configuration file.\r\nconfig_version=5\r\n\r\n[application]\r\n\r\nconfig/name=\"Game\"\r\nconfig/description=\"Two\r\n[application]\r\nconfig/name=\\\"decoy\\\"\"\r\nrun/main_scene=\"uid://c1main\"\r\nconfig/features=PackedStringArray(\"4.8\")\r\n\r\n[display]\r\n\r\nwindow/size/mode=1\r\n";

const COMMAND: Command = Command::File(FileCommand::ProjectSettings);

fn scene(uid: &str) -> String {
    let head = ["[gd_scene format=3 uid=\"", uid, "\"]\n"].concat();
    [&head, "\n[node name=\"Main\" type=\"Node2D\"]\n"].concat()
}

/// A studio working in a project with these engine settings and two scenes.
fn working(name: &str, settings: &str) -> Result<(Studio, PathBuf), Box<dyn std::error::Error>> {
    let folder = Scratch::named(&["project-settings-", name].concat())?;
    let dir = folder.path().to_path_buf();
    fs::write(dir.join("project.godot"), settings)?;
    fs::write(dir.join("main.tscn"), scene("uid://c1main"))?;
    fs::create_dir_all(dir.join("levels"))?;
    fs::write(dir.join("levels").join("two.tscn"), scene("uid://c2two"))?;
    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.scratch.push(folder);
    studio.prefs.project = Some(dir.clone());
    studio.project_active = true;
    Ok((studio, dir))
}

fn send(studio: &mut Studio, action: Action) {
    drop(studio.update(Message::File(action)));
    studio.deliver();
}

fn say(studio: &mut Studio, message: Msg) {
    send(studio, Action::ProjectSettings(message));
}

fn opened(name: &str, settings: &str) -> Result<(Studio, PathBuf), Box<dyn std::error::Error>> {
    let (mut studio, dir) = working(name, settings)?;
    send(&mut studio, Action::Command(FileCommand::ProjectSettings));
    Ok((studio, dir))
}

fn form(studio: &Studio) -> Result<&Form, &'static str> {
    match &studio.files.dialog {
        Some(Dialog::Project(form)) => Ok(form),
        _ => Err("the project settings are not open"),
    }
}

fn held(dir: &std::path::Path) -> std::io::Result<String> {
    fs::read_to_string(dir.join("project.godot"))
}

fn at(path: &str) -> Choice {
    Choice::Scene(path.to_owned())
}

#[test]
fn the_menu_entry_needs_an_open_project() -> Outcome {
    let (mut studio, _dir) = working("entry", SETTINGS)?;
    assert!(COMMAND.message(&studio).is_some());
    let listed = studio.commands("Project Settings");
    assert!(listed.iter().any(|held| held.command == COMMAND));
    studio.project_active = false;
    assert!(COMMAND.message(&studio).is_none());
    send(&mut studio, Action::Command(FileCommand::ProjectSettings));
    assert!(studio.files.dialog.is_none());
    Ok(())
}

#[test]
fn the_dialog_shows_the_name_and_the_scenes_of_the_project() -> Outcome {
    let (studio, _dir) = opened("shown", SETTINGS)?;
    let form = form(&studio)?;
    assert_eq!(form.name(), "Game");
    assert_eq!(form.scene(), &at("res://main.tscn"));
    assert_eq!(
        form.choices(),
        [
            Choice::Unset,
            at("res://levels/two.tscn"),
            at("res://main.tscn")
        ]
    );
    Ok(())
}

#[test]
fn saving_rewrites_only_the_keys_that_changed() -> Outcome {
    let (mut studio, dir) = opened("changed", SETTINGS)?;
    say(&mut studio, Msg::Name(String::from("My \"own\" game")));
    send(&mut studio, Action::Submit);
    let renamed = SETTINGS.replacen(
        "config/name=\"Game\"",
        "config/name=\"My \\\"own\\\" game\"",
        1,
    );
    assert_eq!(held(&dir)?, renamed);
    assert!(studio.files.dialog.is_none());
    send(&mut studio, Action::Command(FileCommand::ProjectSettings));
    say(&mut studio, Msg::Scene(at("res://levels/two.tscn")));
    send(&mut studio, Action::Default);
    let moved = renamed.replacen("uid://c1main", "res://levels/two.tscn", 1);
    assert_eq!(held(&dir)?, moved);
    Ok(())
}

#[test]
fn the_main_scene_can_be_left_unset_and_set_again() -> Outcome {
    let (mut studio, dir) = opened("unset", SETTINGS)?;
    say(&mut studio, Msg::Scene(Choice::Unset));
    send(&mut studio, Action::Submit);
    let unset = SETTINGS.replacen("run/main_scene=\"uid://c1main\"\r\n", "", 1);
    assert_eq!(held(&dir)?, unset);
    send(&mut studio, Action::Command(FileCommand::ProjectSettings));
    assert_eq!(form(&studio)?.scene(), &Choice::Unset);
    say(&mut studio, Msg::Scene(at("res://main.tscn")));
    send(&mut studio, Action::Submit);
    // A key that was removed comes back after the last of its section.
    let set = unset.replacen(
        "(\"4.8\")\r\n",
        "(\"4.8\")\r\nrun/main_scene=\"res://main.tscn\"\r\n",
        1,
    );
    assert_eq!(held(&dir)?, set);
    Ok(())
}

#[test]
fn a_project_without_the_section_gets_it() -> Outcome {
    let (mut studio, dir) = opened("bare", "config_version=5")?;
    say(&mut studio, Msg::Name(String::from("  New  ")));
    send(&mut studio, Action::Submit);
    let made = "config_version=5\n\n[application]\n\nconfig/name=\"New\"\n";
    assert_eq!(held(&dir)?, made);
    Ok(())
}

#[test]
fn an_empty_name_is_refused_and_changes_nothing() -> Outcome {
    let (mut studio, dir) = opened("empty", SETTINGS)?;
    say(&mut studio, Msg::Name(String::from("   ")));
    say(&mut studio, Msg::Scene(Choice::Unset));
    send(&mut studio, Action::Submit);
    assert_eq!(form(&studio)?.error(), Some(UNNAMED));
    assert_eq!(held(&dir)?, SETTINGS);
    Ok(())
}

#[test]
fn settings_that_cannot_be_read_are_refused() -> Outcome {
    let broken = "[application\n";
    let (mut studio, dir) = opened("broken", broken)?;
    assert!(form(&studio)?.error().is_some());
    say(&mut studio, Msg::Name(String::from("Other")));
    send(&mut studio, Action::Submit);
    assert!(form(&studio)?.error().is_some());
    assert_eq!(held(&dir)?, broken);
    Ok(())
}

#[test]
fn settings_that_cannot_be_written_are_refused() -> Outcome {
    let (mut studio, dir) = opened("locked", SETTINGS)?;
    let file = dir.join("project.godot");
    let mut permissions = fs::metadata(&file)?.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&file, permissions.clone())?;
    say(&mut studio, Msg::Name(String::from("Other")));
    send(&mut studio, Action::Submit);
    let refused = form(&studio).map(|form| form.error().is_some());
    let kept = held(&dir);
    // Windows only: the flag is the read-only attribute and nothing else.
    #[expect(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(&file, permissions)?;
    assert!(refused?);
    assert_eq!(kept?, SETTINGS);
    Ok(())
}

#[test]
fn a_file_changed_since_it_was_read_is_left_alone() -> Outcome {
    let (mut studio, dir) = opened("outside", SETTINGS)?;
    let outside = [SETTINGS, "; theirs\r\n"].concat();
    fs::write(dir.join("project.godot"), &outside)?;
    say(&mut studio, Msg::Name(String::from("Other")));
    send(&mut studio, Action::Submit);
    assert!(form(&studio)?.error().is_some());
    assert_eq!(held(&dir)?, outside);
    Ok(())
}

#[test]
fn an_image_of_the_game_is_saved_and_only_a_file_of_the_project() -> Outcome {
    let (mut studio, dir) = opened("images", SETTINGS)?;
    fs::write(dir.join("mark.webp"), "RIFF")?;
    say(
        &mut studio,
        Msg::Image(builder::ICON_IMAGE, String::from("res://gone.png")),
    );
    send(&mut studio, Action::Submit);
    assert!(form(&studio)?.error().is_some());
    assert_eq!(held(&dir)?, SETTINGS);
    say(
        &mut studio,
        Msg::Image(builder::ICON_IMAGE, String::from(" res://mark.webp ")),
    );
    send(&mut studio, Action::Submit);
    assert!(studio.files.dialog.is_none());
    assert!(held(&dir)?.contains("config/icon=\"res://mark.webp\""));
    send(&mut studio, Action::Command(FileCommand::ProjectSettings));
    assert_eq!(form(&studio)?.image(builder::ICON_IMAGE), "res://mark.webp");
    say(&mut studio, Msg::Image(builder::ICON_IMAGE, String::new()));
    send(&mut studio, Action::Submit);
    assert!(!held(&dir)?.contains("config/icon"));
    Ok(())
}

#[test]
fn escape_cancels_without_writing() -> Outcome {
    let (mut studio, dir) = opened("cancel", SETTINGS)?;
    say(&mut studio, Msg::Name(String::from("Other")));
    drop(studio.update(Message::Escape));
    studio.deliver();
    assert!(studio.files.dialog.is_none());
    assert_eq!(held(&dir)?, SETTINGS);
    Ok(())
}
