//! Leaving a game project, and what a start offers.

use super::hub::{allow, bare_game, hub, open_in};
use super::*;
use crate::studio::app::Sources;
use crate::studio::welcome::{Msg, Request};

impl Editor {
    /// Open a new project without documents and start one in it.
    fn start_project(&mut self, name: &str) -> Outcome {
        let dir = bare_game(&self.scratch, name)?;
        hub(self, Msg::Ask(Request::OpenFolder(dir)));
        self.settle();
        allow(self);
        self.command(F::New);
        self.settle();
        Ok(())
    }
}

#[test]
fn closing_a_project_asks_for_what_is_not_saved_and_leaves_the_rest_open() -> Outcome {
    let mut editor = Editor::new()?;
    let before = editor.documents();
    editor.start_project("Quest")?;
    let dir = editor.scratch.file("Quest");
    editor.command(F::Save);
    editor.settle();
    editor.act(Action::Name(String::from("Hero")));
    editor.act(Action::Submit);
    editor.settle();
    // The first graph is offered as the startup document.
    editor.act(Action::Cancel);
    assert!(dir.join("Hero.fwdoc").exists());
    editor.add();

    editor.command(F::CloseProject);
    let asked = |editor: &Editor| {
        let after = After::Project;
        matches!(editor.dialog(), Some(Dialog::Unsaved { after: held, .. }) if *held == after)
    };
    assert!(asked(&editor));
    editor.act(Action::Cancel);
    assert!(open_in(&editor, &dir));
    editor.command(F::CloseProject);
    editor.act(Action::Confirm);
    editor.settle();
    assert_eq!(editor.studio.prefs.project, None);
    assert_eq!(editor.documents(), before);
    Ok(())
}

#[test]
fn a_start_offers_the_remembered_project_without_opening_it() -> Outcome {
    let mut editor = Editor::new()?;
    let dir = editor.scratch.file("Quest");
    fs::create_dir(&dir)?;
    fs::write(dir.join("project.godot"), "config_version=5\n")?;
    let preferences = editor.scratch.file("preferences.txt");
    editor.studio.preferences = Some(preferences.clone());
    editor.studio.choose_project(Some(dir.clone()));
    let stored = fs::read(&preferences)?;

    let mut editor = Editor::over(editor.scratch)?;
    drop(editor.studio.start_from(Sources {
        preferences: Some(preferences.clone()),
        folder: Some(editor.scratch.path().to_path_buf()),
        drafts: Some(editor.scratch.file("recovery")),
        projects: None,
        named: Some(editor.scratch.file("Elsewhere")),
        asked: None,
    }));
    editor.settle();
    assert_eq!(editor.studio.project_path(), None);
    assert_eq!(editor.studio.startup_project(), Some(dir.as_path()));
    assert_eq!(editor.studio.project_name(), "No project");
    assert_eq!(fs::read(&preferences)?, stored);
    // With nothing remembered, what the environment names is offered.
    editor.studio.prefs.project = None;
    let named = editor.scratch.file("Elsewhere");
    assert_eq!(editor.studio.startup_project(), Some(named.as_path()));
    Ok(())
}

#[test]
fn a_project_stays_open_while_it_is_being_run_or_written() -> Outcome {
    let mut editor = Editor::new()?;
    editor.start_project("Quest")?;
    let dir = editor.scratch.file("Quest");
    editor.command(F::Save);
    editor.settle();
    editor.act(Action::Name(String::from("Hero")));
    editor.act(Action::Submit);
    editor.settle();
    // The first graph is offered as the startup document.
    editor.act(Action::Cancel);
    let documents = editor.documents();

    editor.add();
    editor.command(F::Save);
    editor.command(F::CloseProject);
    assert_eq!(
        editor.studio.status,
        "Wait for the save to finish before closing"
    );
    editor.settle();

    editor.studio.run.start_waiting();
    editor.command(F::CloseProject);
    assert_eq!(
        editor.studio.status,
        "Stop the game before closing the project"
    );
    assert!(open_in(&editor, &dir));
    assert_eq!(editor.documents(), documents);
    Ok(())
}

#[test]
fn a_migration_report_survives_the_decisions_that_take_its_place() -> Outcome {
    let report = |editor: &Editor| {
        let root = editor.scratch.file("Adopted");
        Dialog::Report(Box::new(crate::studio::welcome::Pending::waiting(&root)))
    };
    let shown = |editor: &Editor| matches!(editor.dialog(), Some(Dialog::Report(_)));

    // A save conflict arrives while the report is in front.
    let mut editor = Editor::new()?;
    editor.save_as("Shared");
    editor.settle();
    fs::write(editor.scratch.file("Shared.fwdoc"), "theirs")?;
    editor.add();
    editor.command(F::Save);
    let waiting = report(&editor);
    editor.studio.files.ask(waiting);
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Conflict { .. })));
    editor.act(Action::Cancel);
    assert!(shown(&editor));

    // Closing another project asks about its second document after a save.
    let mut editor = Editor::new()?;
    editor.start_project("Quest")?;
    for name in ["Hero", "Second"] {
        if name == "Second" {
            editor.command(F::New);
        }
        editor.command(F::Save);
        editor.settle();
        editor.act(Action::Name(String::from(name)));
        editor.act(Action::Submit);
        editor.settle();
        editor.act(Action::Cancel);
        editor.add();
    }
    let waiting = report(&editor);
    editor.studio.files.notice(waiting);
    editor.command(F::CloseProject);
    editor.act(Action::Confirm);
    assert!(shown(&editor));
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Unsaved { .. })));
    editor.act(Action::Discard);
    assert!(shown(&editor));
    Ok(())
}

#[test]
fn a_save_that_fails_keeps_the_project_and_a_close_leaves_no_fallback() -> Outcome {
    let mut editor = Editor::new()?;
    editor.start_project("Quest")?;
    let dir = editor.scratch.file("Quest");
    editor.command(F::Save);
    editor.settle();
    editor.act(Action::Name(String::from("Hero")));
    editor.act(Action::Submit);
    editor.settle();
    // The first graph is offered as the startup document.
    editor.act(Action::Cancel);
    // A folder where the document was cannot be written over.
    let file = dir.join("Hero.fwdoc");
    fs::remove_file(&file)?;
    fs::create_dir(&file)?;
    editor.add();
    editor.command(F::CloseProject);
    editor.act(Action::Confirm);
    editor.settle();
    assert!(matches!(
        editor.dialog(),
        Some(Dialog::Notice { .. } | Dialog::Conflict { .. })
    ));
    assert!(open_in(&editor, &dir));
    assert!(editor.dirty());

    // What the environment names is not taken up by the closed session.
    editor.studio.named_project = Some(dir.clone());
    editor.act(Action::Cancel);
    editor.command(F::CloseProject);
    editor.act(Action::Discard);
    editor.settle();
    assert_eq!(editor.studio.project_path(), None);
    assert!(editor.studio.project_folder().is_none());
    assert!(editor.studio.warrant().is_none());
    Ok(())
}

#[test]
fn a_copy_of_a_document_is_not_written_into_its_project() -> Outcome {
    let mut editor = Editor::new()?;
    editor.start_project("Quest")?;
    let dir = editor.scratch.file("Quest");
    editor.command(F::Save);
    editor.settle();
    editor.act(Action::Name(String::from("Hero")));
    editor.act(Action::Submit);
    editor.settle();
    // The first graph is offered as the startup document.
    editor.act(Action::Cancel);

    // The chooser starts outside the project, whose documents it copies.
    editor.command(F::ExportDocument);
    editor.settle();
    editor.act(Action::Name(String::from("Again")));
    editor.act(Action::Submit);
    editor.settle();
    assert!(!dir.join("Again.fwdoc").exists());
    assert!(editor.scratch.file("Again.fwdoc").exists());

    // A place inside the project is refused and keeps the chooser.
    editor.command(F::ExportDocument);
    editor.settle();
    editor.act(Action::Location(crate::storage::display(&dir)));
    editor.act(Action::Go);
    editor.settle();
    editor.act(Action::Name(String::from("Twice")));
    editor.act(Action::Submit);
    editor.settle();
    assert!(!dir.join("Twice.fwdoc").exists());
    assert!(matches!(editor.dialog(), Some(Dialog::Browse(_))));
    Ok(())
}
