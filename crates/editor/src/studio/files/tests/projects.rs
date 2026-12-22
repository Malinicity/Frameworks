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
