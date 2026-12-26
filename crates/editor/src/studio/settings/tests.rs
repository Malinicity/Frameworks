use super::{Field, Hint};
use crate::storage::preferences;
use crate::storage::tests::{Scratch, fake_engine};
use crate::studio::files::{Action, Dialog, FileCommand};
use crate::studio::run::project;
use crate::studio::welcome::Request;
use crate::studio::{Message, Studio};
use std::path::{Path, PathBuf};

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn scratch(name: &str) -> std::io::Result<Scratch> {
    Scratch::named(&["settings-", name].concat())
}

/// A program that says what an engine says to `--version`.
fn engine(dir: &Path, says: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let said = says.escape_default().to_string();
    let body = [
        "std::io::Write::write_all(&mut std::io::stdout(), b\"",
        &said,
        "\\n\").ok();",
    ]
    .concat();
    Ok(fake_engine(dir, &body)?)
}

fn project_folder(dir: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let folder = dir.join("game");
    std::fs::create_dir_all(&folder)?;
    let text = "[application]\nconfig/name=\"Empty\"\n";
    std::fs::write(folder.join("project.godot"), text)?;
    Ok(folder)
}

fn opened(name: &str) -> Result<(Studio, PathBuf), Box<dyn std::error::Error>> {
    let folder = scratch(name)?;
    let dir = folder.path().to_path_buf();
    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.scratch.push(folder);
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
fn a_valid_engine_is_kept_and_a_valid_project_is_asked_of_the_hub() -> Outcome {
    let (mut studio, dir) = opened("valid")?;
    let (program, game) = (engine(&dir, "4.8.stable.test")?, project_folder(&dir)?);
    type_in(&mut studio, Field::Engine, &program);
    type_in(&mut studio, Field::Project, &game);
    assert_eq!(form(&studio)?.hint(Field::Engine), &Hint::Found);
    assert_eq!(form(&studio)?.hint(Field::Project), &Hint::Found);
    save(&mut studio);
    assert!(studio.files.dialog.is_none(), "{:?}", studio.status);
    assert_eq!(studio.prefs.engine.as_deref(), Some(program.as_path()));
    // The project is opened like any folder, which the hub does.
    let asked = Request::OpenFolder(game.clone());
    assert_eq!(studio.hub.asked(), Some(&asked));
    // What Build and Run read is what was chosen, over the environment.
    assert_eq!(project::engine(studio.prefs.engine.as_deref()), Ok(program));
    assert_eq!(
        project::game_of(Some(game.clone().into_os_string()), dir.join("sandbox"))?,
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
    type_in(&mut studio, Field::Engine, &dir.join("nowhere"));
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
    type_in(&mut studio, Field::Project, &dir);
    assert!(matches!(
        form(&studio)?.hint(Field::Project),
        Hint::Problem(_)
    ));
    save(&mut studio);
    assert!(
        form(&studio)?
            .error()
            .is_some_and(|why| why.contains("project.godot"))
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
    let gone = PathBuf::from("/frameworks-no-such-folder/godot");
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
    type_in(&mut studio, Field::Project, &project_folder(&dir)?);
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

fn choose(studio: &mut Studio, change: super::Change) {
    drop(studio.update(Message::File(Action::Preference(change))));
}

#[test]
fn reopening_is_saved_as_it_is_chosen_and_only_where_there_is_a_file() -> Outcome {
    let (mut studio, _) = opened("reopen")?;
    let file = studio.preferences.clone().ok_or("no preferences file")?;
    for on in [true, false, true] {
        choose(&mut studio, super::Change::ReopenLast(on));
        assert_eq!(preferences::read(&file).reopen_last_project, on);
        assert!(studio.files.dialog.is_some());
    }
    studio.preferences = None;
    choose(&mut studio, super::Change::ReopenLast(false));
    assert!(studio.prefs.reopen_last_project);
    Ok(())
}

#[test]
fn a_file_changed_by_another_editor_is_kept_until_the_preferences_are_reloaded() -> Outcome {
    let (mut studio, dir) = opened("conflict")?;
    let file = studio.preferences.clone().ok_or("no preferences file")?;
    let ours = project_folder(&dir)?;
    studio.choose_project(Some(ours.clone()));
    choose(&mut studio, super::Change::ReopenLast(true));
    let theirs = "frameworks-preferences 1\njump-to-errors on\nproject /home/someone/theirs\n";
    std::fs::write(&file, theirs)?;

    choose(&mut studio, super::Change::ReopenLast(false));
    assert!(
        studio.prefs.reopen_last_project,
        "the toggle was not reverted"
    );
    assert!(studio.status.contains("reload"), "{}", studio.status);
    assert_eq!(form(&studio)?.error(), None, "it is said beside Reload");
    studio.store_preferences();
    assert_eq!(std::fs::read_to_string(&file)?, theirs);

    choose(&mut studio, super::Change::Reload);
    assert!(studio.prefs.jump_to_errors && !studio.prefs.reopen_last_project);
    assert_eq!(studio.prefs.project.as_ref(), Some(&ours));
    assert_eq!(
        form(&studio)?.text(Field::Project),
        ours.display().to_string()
    );
    choose(&mut studio, super::Change::ReopenLast(true));
    assert_eq!(preferences::read(&file), studio.prefs);
    Ok(())
}

#[test]
fn a_grant_revoked_by_another_instance_is_not_restored_by_an_older_one() -> Outcome {
    let (mut studio, dir) = opened("revoked")?;
    let file = studio.preferences.clone().ok_or("no preferences file")?;
    let ours = project_folder(&dir)?;
    studio.choose_project(Some(ours.clone()));
    studio.allow_project()?;
    let warrant = studio.admitted().ok_or("not allowed")?;
    let root = studio.project_folder().ok_or("no project")?;

    // Another instance takes the grant back.
    let (mut theirs, expect) = preferences::load(&file).map_err(|why| why.message())?;
    theirs.trusted.clear();
    preferences::write(&file, &theirs, expect).map_err(|why| why.message())?;
    let revoked = std::fs::read(&file)?;
    assert!(warrant.check().is_err());

    // Nothing this one still believes is written over it.
    choose(&mut studio, super::Change::ReopenLast(true));
    assert!(studio.status.contains("reload"), "{}", studio.status);
    studio.store_preferences();
    assert!(studio.remember_trust(root.path()).is_err());
    assert_eq!(std::fs::read(&file)?, revoked);

    // What it writes after reading the file again holds no grant.
    choose(&mut studio, super::Change::Reload);
    assert!(studio.prefs.trusted.is_empty());
    choose(&mut studio, super::Change::ReopenLast(true));
    let stored = preferences::read(&file);
    assert!(stored.reopen_last_project && stored.trusted.is_empty());
    assert!(studio.admitted().is_none());
    Ok(())
}

#[test]
fn a_file_of_another_version_is_never_written() -> Outcome {
    let (mut studio, _) = opened("version")?;
    let file = studio.preferences.clone().ok_or("no preferences file")?;
    let newer = "frameworks-preferences 2\n";
    std::fs::create_dir_all(file.parent().ok_or("no state folder")?)?;
    std::fs::write(&file, newer)?;
    studio.load_preferences();
    choose(&mut studio, super::Change::ReopenLast(true));
    choose(&mut studio, super::Change::Reload);
    assert!(!studio.prefs.reopen_last_project);
    assert!(
        studio.status.contains("another version"),
        "{}",
        studio.status
    );
    assert_eq!(std::fs::read_to_string(&file)?, newer);
    Ok(())
}

#[test]
fn an_empty_field_says_what_stands_in_its_place() -> Outcome {
    let folder = scratch("environment")?;
    let dir = folder.path();
    let program = engine(dir, "4.8.stable.test")?;
    assert_eq!(super::hint(Field::Project, ""), super::NO_PROJECT);

    assert_eq!(
        super::default_engine(Some(program.into())),
        Hint::Default("Using GDRUST_GODOT_BIN from the environment")
    );
    assert_eq!(
        super::default_engine(None),
        Hint::Default("Not set · Build and Run need the Godot 4.8 executable")
    );
    let gone = super::default_engine(Some(dir.join("nowhere").into()));
    assert!(
        matches!(&gone, Hint::Problem(why) if why.starts_with("GDRUST_GODOT_BIN")),
        "{gone:?}"
    );
    Ok(())
}

#[test]
fn saving_another_setting_neither_opens_nor_forgets_a_remembered_project() -> Outcome {
    let (mut studio, dir) = opened("remembered")?;
    let remembered = project_folder(&dir)?;
    studio.prefs.project = Some(remembered.clone());
    let program = engine(&dir, "4.8.stable.test")?;
    type_in(&mut studio, Field::Engine, &program);
    save(&mut studio);
    assert!(studio.files.dialog.is_none(), "{:?}", studio.status);
    assert_eq!(studio.project_path(), None);
    let file = studio.preferences.clone().ok_or("no preferences file")?;
    let stored = preferences::read(&file);
    assert_eq!(stored.project, Some(remembered));
    assert_eq!(stored.engine, Some(program));
    Ok(())
}

#[test]
fn the_contrast_button_of_the_preferences_works_while_they_are_open() -> Outcome {
    let (mut studio, _) = opened("contrast")?;
    let file = studio.preferences.clone().ok_or("no preferences file")?;
    // The theme is one for the process and other tests load theirs into it, so
    // what is checked is that the message was carried out and kept, and that the
    // look, which says it, writes no status.
    let status = studio.status;
    drop(studio.update(Message::Contrast));
    assert_eq!(studio.status, status);
    assert!(file.exists());
    assert_eq!(preferences::read(&file).contrast, studio.prefs.contrast);
    assert!(matches!(studio.files.dialog, Some(Dialog::Settings(_))));
    crate::theme::set_contrast(crate::theme::Contrast::Standard);
    Ok(())
}
