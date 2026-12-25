//! Recovery drafts: creation, cleanup and restoration.

use super::hub::{allow, at_home, decided, document, game, hub, open_in, screen};
use super::*;
use crate::studio::files::recovery::Choice;
use crate::studio::welcome::{Decision, Msg, Request, Screen, Step};
use std::path::PathBuf;

#[test]
fn a_dirty_document_gets_a_draft_and_loses_it_once_clean() -> Outcome {
    let mut editor = Editor::new()?;
    editor.autosave();
    assert_eq!(editor.drafts(), 0);
    editor.add();
    editor.autosave();
    assert_eq!(editor.drafts(), 1);
    // Undoing the addition keeps its identity spent, which is still unsaved.
    editor.send(Message::Undo);
    editor.autosave();
    assert_eq!(editor.drafts(), 1);
    editor.add();
    editor.autosave();
    editor.save_as("Safe");
    editor.settle();
    assert_eq!(editor.drafts(), 0);
    Ok(())
}

#[test]
fn discarding_a_document_removes_its_draft() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.add();
    editor.autosave();
    assert_eq!(editor.drafts(), 1);
    editor.command(F::Close);
    editor.act(Action::Discard);
    editor.settle();
    assert_eq!(editor.drafts(), 0);
    Ok(())
}

pub(super) fn crashed_with_changes() -> Result<Scratch, Box<dyn Error>> {
    let mut editor = Editor::new()?;
    editor.save_as("Work");
    editor.settle();
    editor.add();
    editor.autosave();
    assert_eq!(editor.drafts(), 1);
    Ok(editor.scratch)
}

#[test]
fn recovery_restores_a_dirty_document_bound_to_its_unchanged_file() -> Outcome {
    let scratch = crashed_with_changes()?;
    let file = scratch.file("Work.fwdoc");
    let original = fs::read(&file)?;
    let mut editor = Editor::over(scratch)?;
    drop(editor.studio.scan_drafts(false));
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Recovery(_))));
    editor.act(Action::Recovery(Choice::Recover(0)));
    editor.settle();
    assert_eq!(editor.nodes(), 8);
    assert_eq!(editor.studio.project_path(), None);
    assert_eq!(
        editor.studio.status,
        "Recovered unsaved work · it lies in no project"
    );
    assert!(editor.bound() && editor.dirty());
    assert_eq!(
        fs::read(&file)?,
        original,
        "recovering never writes the file"
    );
    assert_eq!(editor.drafts(), 1);
    editor.command(F::Save);
    editor.settle();
    assert!(!editor.dirty());
    assert_eq!(editor.drafts(), 0);
    Ok(())
}

/// A project whose `Other.fwdoc`, not its entry, had unsaved changes in an
/// editor that died. It was opened in Safe Mode, so nothing allows it.
fn crashed_in_a_project() -> Result<(Scratch, PathBuf), Box<dyn Error>> {
    let scratch = Scratch::new()?;
    let dir = game(&scratch, "Quest")?;
    fs::write(dir.join("Other.fwdoc"), document(8)?)?;
    let mut editor = at_home(scratch)?;
    hub(&mut editor, Msg::Ask(Request::OpenFolder(dir.clone())));
    editor.settle();
    hub(&mut editor, Msg::OpenSafe);
    editor.settle();
    editor.open("Other.fwdoc");
    editor.add();
    editor.autosave();
    assert_eq!(editor.drafts(), 1);
    Ok((editor.scratch, dir))
}

fn in_front(editor: &Editor) -> Option<&str> {
    let document = editor.studio.workspace.document();
    document.map(|document| document.name())
}

#[test]
fn recovery_in_a_project_asks_as_opening_it_does_and_keeps_the_work_in_front() -> Outcome {
    let (scratch, dir) = crashed_in_a_project()?;
    let original = fs::read(dir.join("Other.fwdoc"))?;
    let mut editor = at_home(scratch)?;
    editor.act(Action::Recovery(Choice::Recover(0)));
    editor.settle();
    assert_eq!(screen(&editor), Screen::Welcome(Step::Trust));
    assert_eq!(editor.studio.project_path(), None);
    allow(&mut editor);
    assert!(open_in(&editor, &dir), "{}", editor.studio.status);
    assert_eq!(screen(&editor), Screen::Workspace);
    // The entry and the recovered document, in place of the one on disk.
    assert_eq!(editor.documents(), 2);
    assert_eq!(in_front(&editor), Some("Other"));
    assert!(editor.bound() && editor.dirty());
    assert_eq!(editor.nodes(), 1);
    assert_eq!(editor.drafts(), 1);
    assert_eq!(fs::read(dir.join("Other.fwdoc"))?, original);
    Ok(())
}

#[test]
fn a_project_that_cannot_be_opened_is_said_and_the_work_stays() -> Outcome {
    let (scratch, dir) = crashed_in_a_project()?;
    fs::write(dir.join("Game.fwks"), "not a project")?;
    let mut editor = at_home(scratch)?;
    editor.act(Action::Recovery(Choice::Recover(0)));
    editor.settle();
    assert!(matches!(decided(&editor), Some(Decision::Rejected(_))));
    assert_eq!(editor.studio.project_path(), None);
    hub(&mut editor, Msg::Resume);
    assert!(editor.bound() && editor.dirty());
    Ok(())
}

#[test]
fn keeping_both_opens_no_project() -> Outcome {
    let (scratch, _dir) = crashed_in_a_project()?;
    let mut editor = at_home(scratch)?;
    editor.act(Action::Recovery(Choice::KeepBoth(0)));
    editor.settle();
    assert_eq!(editor.studio.project_path(), None);
    assert_eq!(screen(&editor), Screen::Workspace);
    assert_eq!(in_front(&editor), Some("Other (recovered)"));
    assert_eq!(
        editor.studio.status,
        "Recovered as a copy · no project was opened"
    );
    Ok(())
}

#[test]
fn the_project_in_use_is_not_left_without_its_question() -> Outcome {
    let (scratch, _dir) = crashed_in_a_project()?;
    let second = game(&scratch, "Second")?;
    let mut editor = at_home(scratch)?;
    editor.act(Action::Cancel);
    hub(&mut editor, Msg::Ask(Request::OpenFolder(second.clone())));
    editor.settle();
    allow(&mut editor);
    editor.add();
    editor.command(F::Recover);
    editor.settle();
    editor.act(Action::Recovery(Choice::Recover(0)));
    editor.settle();
    allow(&mut editor);
    assert!(matches!(editor.dialog(), Some(Dialog::Unsaved { .. })));
    editor.act(Action::Cancel);
    editor.settle();
    assert!(open_in(&editor, &second));
    Ok(())
}

#[test]
fn the_project_waits_until_no_more_drafts_are_being_chosen() -> Outcome {
    let (scratch, dir) = crashed_in_a_project()?;
    let mut editor = at_home(scratch)?;
    editor.act(Action::Cancel);
    hub(&mut editor, Msg::Resume);
    editor.add();
    editor.autosave();
    assert_eq!(editor.drafts(), 2);
    let Editor { studio, scratch } = editor;
    drop(studio);
    let mut editor = at_home(scratch)?;
    // The draft of the project document is listed beside that of the example.
    let Some(Dialog::Recovery(recovery)) = editor.dialog() else {
        return Err(Box::from(Failure("nothing was offered")));
    };
    let inside = recovery.found().iter().position(|found| {
        let draft = found.draft.as_ref();
        draft.is_ok_and(|draft| draft.origin.is_some())
    });
    let inside = inside.ok_or(Failure("no draft of a file"))?;
    editor.act(Action::Recovery(Choice::Recover(inside)));
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Recovery(_))));
    assert_eq!(editor.studio.hub.asked(), None);
    editor.act(Action::Recovery(Choice::Recover(0)));
    editor.settle();
    assert_eq!(
        editor.studio.status,
        "Trust this project, or open it in Safe Mode"
    );
    allow(&mut editor);
    assert!(open_in(&editor, &dir), "{}", editor.studio.status);
    assert_eq!(in_front(&editor), Some("Other"));
    Ok(())
}

#[test]
fn recovery_over_a_changed_file_keeps_both() -> Outcome {
    let scratch = crashed_with_changes()?;
    let file = scratch.file("Work.fwdoc");
    fs::write(&file, "newer external content")?;
    let mut editor = Editor::over(scratch)?;
    drop(editor.studio.scan_drafts(false));
    editor.settle();
    editor.act(Action::Recovery(Choice::Recover(0)));
    editor.settle();
    assert!(!editor.bound() && editor.dirty());
    assert!(
        editor
            .studio
            .workspace
            .document()
            .is_some_and(|document| document.name() == "Work (recovered)")
    );
    assert_eq!(fs::read_to_string(&file)?, "newer external content");
    Ok(())
}

#[test]
fn discarding_a_draft_takes_two_presses_and_postponing_keeps_it() -> Outcome {
    let scratch = crashed_with_changes()?;
    let mut editor = Editor::over(scratch)?;
    drop(editor.studio.scan_drafts(false));
    editor.settle();
    editor.act(Action::Recovery(Choice::Discard(0)));
    editor.settle();
    assert_eq!(editor.drafts(), 1);
    editor.act(Action::Cancel);
    assert_eq!(editor.drafts(), 1);
    editor.command(F::Recover);
    editor.settle();
    editor.act(Action::Recovery(Choice::Discard(0)));
    editor.act(Action::Recovery(Choice::Discard(0)));
    editor.settle();
    assert_eq!(editor.drafts(), 0);
    assert_eq!(editor.documents(), 1);
    Ok(())
}

/// A dirty new document whose draft write has been requested but has not run.
fn with_a_draft_write_in_flight() -> Result<Editor, Box<dyn Error>> {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.add();
    drop(editor.studio.watch_drafts());
    assert!(editor.step(), "the debounce timer was not armed");
    assert_eq!(editor.drafts(), 0, "the write must still be pending");
    Ok(editor)
}

#[test]
fn a_draft_write_finishing_after_a_discard_leaves_nothing() -> Outcome {
    let mut editor = with_a_draft_write_in_flight()?;
    editor.command(F::Close);
    editor.act(Action::Discard);
    while editor.step_newest() {}
    assert_eq!(editor.drafts(), 0);
    Ok(())
}

#[test]
fn a_draft_write_finishing_during_exit_leaves_nothing() -> Outcome {
    let mut editor = with_a_draft_write_in_flight()?;
    editor.command(F::Exit);
    editor.act(Action::Discard);
    editor.settle();
    assert_eq!(editor.drafts(), 0);
    Ok(())
}

#[test]
fn drafts_of_a_running_editor_are_not_offered_to_another() -> Outcome {
    let mut first = Editor::new()?;
    first.add();
    first.autosave();
    assert_eq!(first.drafts(), 1);
    let mut second = Studio::new().map_err(|error| Failure(error.message()))?;
    second.files = Files::new(
        Some(first.scratch.path().to_path_buf()),
        Some(first.scratch.file("recovery")),
    );
    drop(second.scan_drafts(false));
    while let Some(work) = second.files.pending.pop_front() {
        drop(second.update(Message::File((work.run)())));
    }
    assert!(second.files.dialog.is_none());
    Ok(())
}

fn locks(editor: &Editor) -> usize {
    let Ok(entries) = fs::read_dir(editor.scratch.file("recovery")) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|value| value == "lock")
        })
        .count()
}

#[test]
fn a_finished_exit_is_not_undone_by_the_draft_watcher() -> Outcome {
    let mut editor = Editor::new()?;
    editor.add();
    editor.autosave();
    assert_eq!(locks(&editor), 1);
    editor.command(F::Exit);
    editor.act(Action::Discard);
    editor.autosave();
    assert_eq!(editor.drafts(), 0);
    assert_eq!(locks(&editor), 0);
    Ok(())
}

#[test]
fn a_scan_clears_the_lock_of_an_editor_that_is_gone() -> Outcome {
    let mut editor = Editor::new()?;
    let folder = editor.scratch.file("recovery");
    fs::create_dir_all(&folder)?;
    fs::write(folder.join("99.lock"), "")?;
    drop(editor.studio.scan_drafts(false));
    editor.settle();
    assert_eq!(locks(&editor), 0);
    Ok(())
}

#[test]
fn a_removal_requested_earlier_cannot_delete_a_newer_draft() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.add();
    editor.autosave();
    assert_eq!(editor.drafts(), 1);
    // The document becomes clean, so a removal is queued, and dirty again
    // before that removal has run. Workers then finish newest first.
    editor.send(Message::Undo);
    editor.send(Message::Redo);
    editor.step_newest();
    editor.step_newest();
    editor.settle();
    assert!(editor.dirty());
    assert_eq!(editor.drafts(), 1);
    Ok(())
}

#[test]
fn a_draft_taken_by_another_editor_is_not_opened_twice() -> Outcome {
    let mut editor = Editor::over(crashed_with_changes()?)?;
    drop(editor.studio.scan_drafts(false));
    editor.settle();
    let folder = editor.scratch.file("recovery");
    for entry in fs::read_dir(&folder)? {
        let file = entry?.path();
        if file.extension().is_some_and(|value| value == "fwdraft") {
            fs::rename(&file, folder.join("taken.elsewhere"))?;
        }
    }
    let open = editor.documents();
    editor.act(Action::Recovery(Choice::Recover(0)));
    editor.settle();
    assert_eq!(editor.documents(), open);
    assert_eq!(
        editor.studio.status,
        "Another editor already took that recovery draft"
    );
    Ok(())
}

#[test]
fn discard_spares_a_draft_that_changed_after_it_was_listed() -> Outcome {
    let mut editor = Editor::over(crashed_with_changes()?)?;
    drop(editor.studio.scan_drafts(false));
    editor.settle();
    let folder = editor.scratch.file("recovery");
    let mut listed = None;
    for entry in fs::read_dir(&folder)? {
        let file = entry?.path();
        if file.extension().is_some_and(|value| value == "fwdraft") {
            listed = Some(file);
        }
    }
    let file = listed.ok_or(Failure("no draft was listed"))?;
    fs::write(&file, "written by someone after the list was drawn")?;
    editor.act(Action::Recovery(Choice::Discard(0)));
    editor.act(Action::Recovery(Choice::Discard(0)));
    editor.settle();
    assert_eq!(
        fs::read_to_string(&file)?,
        "written by someone after the list was drawn"
    );
    Ok(())
}
