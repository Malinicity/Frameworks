//! What the choosers of projects take, what they ask the hub, and what an
//! opening or a recovery leaves as it was.

use super::hub::{
    SETTINGS, allow, at_home, bare_game, decided, document, folder, game, hub, open_in, same,
    screen, started,
};
use super::*;
use crate::storage::resource_tools::{Batch, Step as Write, apply};
use crate::studio::files::recovery::Choice;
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
    assert_eq!(
        listed(&editor),
        [
            (true, "graphs"),
            (false, "Game.fwks"),
            (false, "project.godot")
        ]
    );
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
fn a_folder_without_a_project_file_is_opened_from_its_engine_project() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = folder(&scratch, "Plain", &[("project.godot", SETTINGS)])?;
    let mut editor = at_home(scratch)?;
    editor.command(F::OpenProject);
    editor.settle();
    enter(&mut editor, "Plain");
    assert_eq!(listed(&editor), [(false, "project.godot")]);
    submit(&mut editor, "project.godot");
    assert!(editor.dialog().is_none());
    assert!(matches!(
        editor.studio.hub.asked(),
        Some(Request::OpenFolder(asked)) if same(Some(asked), &dir)
    ));
    Ok(())
}

#[test]
fn a_project_is_located_by_its_project_file_alone() -> Outcome {
    let scratch = Scratch::new()?;
    bare_game(&scratch, "Quest")?;
    let gone = scratch.file("Gone");
    let mut editor = at_home(scratch)?;
    hub(&mut editor, Msg::Locate(Some(gone)));
    editor.settle();
    enter(&mut editor, "Quest");
    assert_eq!(listed(&editor), [(false, "Game.fwks")]);
    submit(&mut editor, "project.godot");
    assert_eq!(refused(&editor), Some("Enter a valid file name."));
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

/// Ask for the folder `root` and answer the decision about trusting it.
fn opened(editor: &mut Editor, root: &std::path::Path) {
    hub(editor, Msg::Ask(Request::OpenFolder(root.to_path_buf())));
    editor.settle();
    allow(editor);
}

#[test]
fn a_recovered_draft_takes_the_place_of_reopen_and_keeps_one_tab() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = game(&scratch, "Quest")?;
    let mut editor = at_home(scratch)?;
    opened(&mut editor, &dir);
    editor.add();
    editor.autosave();
    assert_eq!(editor.drafts(), 1);
    // The editor dies with its draft behind it.
    let Editor { studio, scratch } = editor;
    drop(studio);

    let mut editor = started(scratch, Some(&dir), true, None)?;
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Recovery(_))));
    assert_eq!(editor.studio.project_path(), None);
    editor.act(Action::Recovery(Choice::Recover(0)));
    editor.settle();
    // The recovered work comes first: the reopen is over, not run over it.
    assert_eq!(editor.studio.project_path(), None);
    opened(&mut editor, &dir);
    assert!(open_in(&editor, &dir), "{}", editor.studio.status);
    assert_eq!(editor.documents(), 1);
    assert!(editor.dirty());
    assert_eq!(editor.nodes(), 1);
    Ok(())
}

#[test]
fn an_edited_example_and_an_outside_document_survive_opening_a_project() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = game(&scratch, "Quest")?;
    let mut editor = at_home(scratch)?;
    hub(&mut editor, Msg::Resume);
    editor.add();
    let example = (editor.studio.workspace.active.document(), editor.nodes());
    editor.command(F::New);
    editor.add();
    editor.save_as("Out");
    editor.settle();
    editor.add();
    let outside = (editor.studio.workspace.active.document(), editor.nodes());
    let written = std::fs::read(editor.scratch.file("Out.fwdoc"))?;

    opened(&mut editor, &dir);
    assert!(open_in(&editor, &dir), "{}", editor.studio.status);
    assert_eq!(editor.documents(), 3);
    for (key, nodes) in [example, outside] {
        let held = editor
            .studio
            .workspace
            .get(key)
            .ok_or(Failure("replaced"))?;
        assert!(held.is_dirty());
        editor.studio.workspace.activate(key);
        assert_eq!(editor.nodes(), nodes);
    }
    assert_eq!(std::fs::read(editor.scratch.file("Out.fwdoc"))?, written);
    Ok(())
}

#[test]
fn a_lost_or_late_recovery_answer_opens_nothing_and_keeps_the_bytes() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = game(&scratch, "Quest")?;
    std::fs::write(dir.join("top.txt"), "before")?;
    let batch = Batch {
        files: vec![builder::Replace {
            path: "top.txt".into(),
            before: b"before".to_vec(),
            after: b"after".to_vec(),
        }],
        moves: Vec::new(),
        pairs: Vec::new(),
    };
    apply(&scratch.file("state"), &dir, &batch, |step| match step {
        Write::Cleanup => Err(std::io::Error::other("stopped")),
        _ => Ok(()),
    })?;
    let mut editor = at_home(scratch)?;
    opened(&mut editor, &dir);
    hub(&mut editor, Msg::Recover);
    let work = editor.studio.files.pending.pop_front();
    let work = work.ok_or(Failure("nothing recovers"))?;
    editor.act(work.lost);
    assert!(!editor.studio.hub.busy());
    assert!(editor.studio.hub.recovery_failure().is_some());
    assert!(matches!(decided(&editor), Some(Decision::Recover { .. })));
    // The worker ran after all: what it says now is not taken.
    editor.act((work.run)());
    editor.settle();
    assert!(matches!(decided(&editor), Some(Decision::Recover { .. })));
    assert_eq!(editor.studio.project_path(), None);
    assert_eq!(std::fs::read(dir.join("top.txt"))?, b"after");
    assert_eq!(
        std::fs::read_to_string(dir.join("graphs/main.fwdoc"))?,
        document(7)?
    );

    // Asked again, it settles and the project is what was committed.
    hub(&mut editor, Msg::Recover);
    editor.settle();
    allow(&mut editor);
    assert!(open_in(&editor, &dir), "{}", editor.studio.status);
    assert_eq!(std::fs::read(dir.join("top.txt"))?, b"after");
    Ok(())
}
