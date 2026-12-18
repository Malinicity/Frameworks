use super::{Field, Hint};
use crate::storage::preferences;
use crate::studio::files::{Action, Dialog, FileCommand};
use crate::studio::run::project;
use crate::studio::{Message, Studio};
use std::path::{Path, PathBuf};

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn scratch(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(["frameworks-settings-", name].concat());
    drop(std::fs::remove_dir_all(&dir));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// A program that says what an engine says to `--version`.
fn engine(dir: &Path, says: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let file = dir.join("engine.cmd");
    std::fs::write(&file, ["@echo ", says, "\r\n"].concat())?;
    Ok(file)
}

fn project_folder(dir: &Path, scene: bool) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let folder = dir.join("game");
    std::fs::create_dir_all(&folder)?;
    let text = if scene {
        "[application]\nrun/main_scene=\"res://main.tscn\"\n"
    } else {
        "[application]\nconfig/name=\"Empty\"\n"
    };
    std::fs::write(folder.join("project.godot"), text)?;
    Ok(folder)
}

fn opened(name: &str) -> Result<(Studio, PathBuf), Box<dyn std::error::Error>> {
    let dir = scratch(name)?;
    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.preferences = Some(dir.join("state").join("preferences.txt"));
    drop(studio.update(Message::File(Action::Command(FileCommand::Preferences))));
    assert!(matches!(studio.files.dialog, Some(Dialog::Settings(_))));
    Ok((studio, dir))
}

fn type_in(studio: &mut Studio, field: Field, value: &Path) {
    let value = value.display().to_string();
    drop(studio.update(Message::File(Action::Setting(field, value))));
}

fn form(studio: &Studio) -> Result<&super::Form, &'static str> {
    match &studio.files.dialog {
        Some(Dialog::Settings(form)) => Ok(form),
        _ => Err("the preferences are not open"),
    }
}

/// Save as the interface does, without waiting on a thread for the check.
fn save(studio: &mut Studio) {
    if let Some(check) = studio.begin_check() {
        let answer = check.run();
        drop(studio.update(Message::File(Action::Checked(check.token, answer))));
    }
}

#[test]
fn an_engine_and_a_project_that_are_valid_are_kept_used_and_stored() -> Outcome {
    let (mut studio, dir) = opened("valid")?;
    let (program, game) = (
        engine(&dir, "4.8.stable.test")?,
        project_folder(&dir, true)?,
    );
    type_in(&mut studio, Field::Engine, &program);
    type_in(&mut studio, Field::Project, &game);
    assert_eq!(form(&studio)?.hint(Field::Engine), &Hint::Found);
    assert_eq!(form(&studio)?.hint(Field::Project), &Hint::Found);
    save(&mut studio);
    assert!(studio.files.dialog.is_none(), "{:?}", studio.status);
    assert_eq!(studio.prefs.engine.as_deref(), Some(program.as_path()));
    assert_eq!(studio.prefs.project.as_deref(), Some(game.as_path()));
    // What Build and Run read is what was chosen, over the environment.
    assert_eq!(project::engine(studio.prefs.engine.as_deref()), Ok(program));
    assert_eq!(
        project::game(studio.prefs.project.as_deref(), dir.join("sandbox"))?,
        project::Game::Own(builder::Project::capture(&game)?)
    );
    // And it is there at the next start.
    let file = studio.preferences.clone().ok_or("no preferences file")?;
    assert_eq!(preferences::read(&file), studio.prefs);
    Ok(())
}

#[test]
fn what_cannot_be_used_is_refused_in_words_and_changes_nothing() -> Outcome {
    let (mut studio, dir) = opened("refused")?;
    let before = studio.prefs.clone();
    type_in(&mut studio, Field::Engine, &dir.join("nowhere.exe"));
    assert!(matches!(
        form(&studio)?.hint(Field::Engine),
        Hint::Problem(_)
    ));
    save(&mut studio);
    assert!(
        form(&studio)?
            .error()
            .is_some_and(|why| why.contains("executable"))
    );

    type_in(&mut studio, Field::Engine, &engine(&dir, "4.7.stable.old")?);
    save(&mut studio);
    assert!(
        form(&studio)?
            .error()
            .is_some_and(|why| why.contains("not Godot 4.8"))
    );

    type_in(
        &mut studio,
        Field::Engine,
        &engine(&dir, "4.8.stable.test")?,
    );
    type_in(&mut studio, Field::Project, &project_folder(&dir, false)?);
    assert!(matches!(
        form(&studio)?.hint(Field::Project),
        Hint::Problem(_)
    ));
    save(&mut studio);
    assert!(
        form(&studio)?
            .error()
            .is_some_and(|why| why.contains("main scene"))
    );

    assert_eq!(studio.prefs, before);
    assert!(studio.preferences.is_some_and(|file| !file.exists()));
    Ok(())
}

#[test]
fn a_path_pasted_with_quotes_is_the_path_and_default_returns_to_the_environment() -> Outcome {
    let (mut studio, dir) = opened("default")?;
    let program = engine(&dir, "4.8.stable.test")?;
    let quoted = PathBuf::from(["\"", &program.display().to_string(), "\""].concat());
    type_in(&mut studio, Field::Engine, &quoted);
    save(&mut studio);
    assert_eq!(studio.prefs.engine.as_deref(), Some(program.as_path()));

    drop(studio.update(Message::File(Action::Command(FileCommand::Preferences))));
    assert_eq!(
        form(&studio)?.text(Field::Engine),
        program.display().to_string()
    );
    drop(studio.update(Message::File(Action::ClearSetting(Field::Engine))));
    assert!(matches!(
        form(&studio)?.hint(Field::Engine),
        Hint::Default(_)
    ));
    save(&mut studio);
    assert_eq!(studio.prefs.engine, None);
    let file = studio.preferences.clone().ok_or("no preferences file")?;
    assert_eq!(preferences::read(&file).engine, None);
    Ok(())
}

#[test]
fn a_choice_that_stopped_being_true_is_never_replaced_by_the_environment() {
    // The engine moved or was uninstalled after it was chosen: Build and Run
    // say so, instead of quietly using another executable.
    let gone = PathBuf::from(r"C:\frameworks-no-such-folder\godot.exe");
    let why = project::engine(Some(&gone));
    assert!(why.is_err_and(|text| text.contains("chosen in Settings")));
}

#[test]
fn an_answer_for_a_form_that_was_edited_or_closed_is_not_taken() -> Outcome {
    let (mut studio, dir) = opened("late")?;
    type_in(
        &mut studio,
        Field::Engine,
        &engine(&dir, "4.8.stable.test")?,
    );
    let check = studio.begin_check().ok_or("no check was started")?;
    assert!(studio.begin_check().is_none(), "a second check was started");
    let answer = check.run();
    type_in(&mut studio, Field::Project, &project_folder(&dir, true)?);
    drop(studio.update(Message::File(Action::Checked(check.token, answer))));
    assert!(studio.files.dialog.is_some(), "an edited form was applied");
    assert_eq!(studio.prefs.engine, None);

    let check = studio.begin_check().ok_or("no check was started")?;
    let answer = check.run();
    drop(studio.update(Message::File(Action::Cancel)));
    drop(studio.update(Message::File(Action::Command(FileCommand::Preferences))));
    drop(studio.update(Message::File(Action::Checked(check.token, answer))));
    assert!(studio.files.dialog.is_some());
    assert_eq!(studio.prefs.engine, None);
    Ok(())
}

#[test]
fn an_empty_field_says_what_the_environment_puts_there() -> Outcome {
    let dir = scratch("environment")?;
    let (program, game) = (
        engine(&dir, "4.8.stable.test")?,
        project_folder(&dir, true)?,
    );
    assert_eq!(
        super::default_project(Some(game.into())),
        Hint::Default("Using FRAMEWORKS_PROJECT from the environment")
    );
    assert_eq!(
        super::default_project(None),
        Hint::Default("Run starts the editor's own sandbox project")
    );
    let gone = super::default_project(Some(dir.join("nowhere").into()));
    assert!(
        matches!(&gone, Hint::Problem(why) if why.starts_with("FRAMEWORKS_PROJECT")),
        "{gone:?}"
    );

    assert_eq!(
        super::default_engine(Some(program.into())),
        Hint::Default("Using GDRUST_GODOT_BIN from the environment")
    );
    assert_eq!(
        super::default_engine(None),
        Hint::Default("Not set · Build and Run need the Godot 4.8 executable")
    );
    let gone = super::default_engine(Some(dir.join("nowhere.exe").into()));
    assert!(
        matches!(&gone, Hint::Problem(why) if why.starts_with("GDRUST_GODOT_BIN")),
        "{gone:?}"
    );
    Ok(())
}
