//! What the choosers of projects take, and what they ask the hub.

use super::hub::{
    SETTINGS, allow, at_home, bare_game, decided, folder, game, hub, open_in, same, screen,
};
use super::*;
use crate::studio::settings::Field;
use crate::studio::welcome::{Decision, Msg, Request, Screen, Step};

fn listed(editor: &Editor) -> Vec<(bool, &str)> {
    let Some(Dialog::Browse(browser)) = editor.dialog() else {
        return Vec::new();
    };
    let entries = browser.entries().iter();
    entries
        .map(|entry| (entry.folder, entry.name.as_str()))
        .collect()
}

fn refused(editor: &Editor) -> Option<&'static str> {
    match editor.dialog() {
        Some(Dialog::Browse(browser)) => browser.error().map(|held| held.0),
        _ => None,
    }
}

/// Go into the folder `name` of the one the chooser shows.
fn enter(editor: &mut Editor, name: &str) {
    editor.act(Action::Choose(crate::studio::files::Entry {
        folder: true,
        name: name.to_owned(),
    }));
    editor.settle();
}

fn submit(editor: &mut Editor, name: &str) {
    editor.act(Action::Name(name.to_owned()));
    editor.act(Action::Submit);
    editor.settle();
}

#[test]
fn a_project_is_opened_from_its_file_named_in_full() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = game(&scratch, "Quest")?;
    let mut editor = at_home(scratch)?;
    editor.command(F::OpenProject);
    editor.settle();
    enter(&mut editor, "Quest");
    assert_eq!(listed(&editor), [(true, "graphs"), (false, "Game.fwks")]);
    // No name is completed, and no other file stands for the one asked.
    submit(&mut editor, "Game");
    assert_eq!(refused(&editor), Some("Enter a valid file name."));
    submit(&mut editor, "Other.fwks");
    assert_eq!(refused(&editor), Some("The file or folder does not exist."));
    assert_eq!(editor.studio.project_path(), None);
    submit(&mut editor, "Game.fwks");
    assert!(editor.dialog().is_none());
    allow(&mut editor);
    assert!(open_in(&editor, &dir));
    Ok(())
}

#[test]
fn a_folder_is_opened_or_imported_as_it_is_and_nothing_is_made() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = bare_game(&scratch, "Quest")?;
    let foreign = folder(&scratch, "Foreign", &[("project.godot", SETTINGS)])?;
    let mut editor = at_home(scratch)?;
    editor.command(F::ImportProject);
    editor.settle();
    enter(&mut editor, "Foreign");
    assert!(listed(&editor).is_empty(), "files are not listed");
    submit(&mut editor, "Missing");
    assert_eq!(refused(&editor), Some("The file or folder does not exist."));
    assert!(!foreign.join("Missing").exists());
    submit(&mut editor, "");
    assert!(matches!(
        editor.studio.hub.asked(),
        Some(Request::ImportFolder(asked)) if same(Some(asked), &foreign)
    ));
    assert!(matches!(decided(&editor), Some(Decision::Review(_))));
    assert_eq!(std::fs::read_dir(&foreign)?.count(), 1);

    editor.command(F::OpenFolder);
    editor.settle();
    // The chooser is back beside the folder taken: one inside is taken by name.
    submit(&mut editor, "Quest");
    allow(&mut editor);
    assert!(open_in(&editor, &dir));
    Ok(())
}

#[test]
fn a_located_file_takes_the_row_of_the_project_it_stands_for() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = bare_game(&scratch, "Quest")?;
    let gone = scratch.file("Gone");
    let mut editor = at_home(scratch)?;
    hub(&mut editor, Msg::Locate(Some(gone.clone())));
    editor.settle();
    enter(&mut editor, "Quest");
    submit(&mut editor, "Game.fwks");
    allow(&mut editor);
    assert!(matches!(
        editor.studio.hub.asked(),
        Some(Request::OpenManifest { replacing: Some(from), .. }) if *from == gone
    ));
    assert!(open_in(&editor, &dir));
    Ok(())
}

#[test]
fn the_location_of_a_new_project_is_kept_for_its_form() -> Outcome {
    let scratch = Scratch::new()?;
    let games = folder(&scratch, "Games", &[])?;
    let mut editor = at_home(scratch)?;
    editor.command(F::NewProject);
    assert_eq!(screen(&editor), Screen::Welcome(Step::New));
    hub(&mut editor, Msg::ChooseParent);
    editor.settle();
    enter(&mut editor, "Games");
    submit(&mut editor, "");
    assert!(editor.dialog().is_none());
    assert_eq!(screen(&editor), Screen::Welcome(Step::New));
    assert!(same(editor.studio.hub.new_parent(), &games));
    assert_eq!(editor.studio.project_path(), None);
    assert_eq!(std::fs::read_dir(&games)?.count(), 0);
    Ok(())
}

/// Save the preferences with `root` in the project field.
fn prefer(editor: &mut Editor, root: String) {
    editor.command(F::Preferences);
    editor.studio.type_setting(Field::Project, root);
    drop(editor.studio.submit_settings());
    editor.act(Action::Checked(editor.studio.checks, Ok(None)));
    editor.settle();
}

#[test]
fn another_root_from_the_preferences_waits_for_the_project_to_be_closed() -> Outcome {
    let scratch = Scratch::new()?;
    let first = game(&scratch, "First")?;
    let second = bare_game(&scratch, "Second")?;
    let mut editor = at_home(scratch)?;
    hub(&mut editor, Msg::Ask(Request::OpenFolder(first.clone())));
    editor.settle();
    allow(&mut editor);
    editor.add();

    // An empty field closes nothing.
    prefer(&mut editor, String::new());
    assert!(editor.dialog().is_none());
    assert_eq!(editor.studio.status, "Preferences unchanged");
    assert!(open_in(&editor, &first));

    let typed = second.display().to_string();
    prefer(&mut editor, typed.clone());
    allow(&mut editor);
    assert!(matches!(editor.dialog(), Some(Dialog::Unsaved { .. })));
    assert!(open_in(&editor, &first));
    editor.act(Action::Cancel);
    editor.settle();
    assert!(open_in(&editor, &first));

    prefer(&mut editor, typed);
    allow(&mut editor);
    editor.act(Action::Discard);
    editor.settle();
    assert!(open_in(&editor, &second));
    Ok(())
}
