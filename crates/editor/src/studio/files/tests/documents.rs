//! Open Recent and Revert to Saved, end to end against real files.

use super::*;
use crate::storage::StoreError;
use crate::studio::files::RecentChoice as R;
use crate::studio::files::recovery::Choice;

/// Its second connection, on line 9, takes the input the first one holds.
const TAKEN_TWICE: &str = "frameworks-document 1
catalog core 1
document 000000000000000000000000000000aa
graph 0 \"Loop\"
counters nodes=2 edges=2 frames=0
node 0 add character
node 1 multiply character
edge 1 0.result -> 1.left
edge 2 0.result -> 1.left
layout
place 0 0 0
place 1 300 0
end graph
end document
";

#[test]
fn a_rejected_connection_is_said_once_with_its_reason() -> Outcome {
    let refused = visual::document::decode(TAKEN_TWICE).err();
    let error = StoreError::Format(refused.ok_or(Failure("the document was admitted"))?);
    let said = error.said();
    assert!(said.starts_with("Graph 0, connection 2 "), "{said}");
    assert_eq!(said.matches(error.message()).count(), 1, "{said}");
    Ok(())
}

#[test]
fn a_rejected_connection_is_told_and_the_open_document_stays() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("Good");
    editor.settle();
    editor.add();
    fs::write(editor.scratch.file("Broken.fwdoc"), TAKEN_TWICE)?;
    let (active, nodes) = (editor.studio.workspace.active, editor.nodes());
    editor.open("Broken.fwdoc");
    let Some(Dialog::Browse(browser)) = editor.dialog() else {
        return Err(Box::new(Failure("the chooser closed on a rejected file")));
    };
    assert_eq!(browser.error().and_then(|(_, line)| line), Some(9));
    let told = browser.told().ok_or(Failure("no connection was told"))?;
    assert!(
        told.starts_with("Graph 0, connection 2 from node 0 pin result to node 1 pin left"),
        "{told}"
    );
    assert!(told.contains("Connection 1 already holds"), "{told}");
    assert_eq!(editor.documents(), 1);
    assert_eq!(editor.studio.workspace.active, active);
    assert_eq!(editor.nodes(), nodes);
    Ok(())
}

fn started(scratch: Scratch) -> Result<Editor, Box<dyn Error>> {
    let mut editor = Editor::over(scratch)?;
    drop(editor.studio.load_recent());
    editor.settle();
    Ok(editor)
}

fn saved(name: &str) -> Result<Editor, Box<dyn Error>> {
    let mut editor = started(Scratch::new()?)?;
    editor.command(F::New);
    editor.add();
    editor.save_as(name);
    editor.settle();
    Ok(editor)
}

fn listed(editor: &mut Editor) -> Result<Vec<(String, bool)>, Failure> {
    editor.command(F::Recent);
    editor.settle();
    let Some(Dialog::Recent(list)) = editor.dialog() else {
        return Err(Failure("the list did not open"));
    };
    let mut names = Vec::new();
    for item in list.items() {
        let name = item.path.file_stem().ok_or(Failure("a path had no name"))?;
        names.push((name.to_string_lossy().into_owned(), item.available));
    }
    editor.act(Action::Cancel);
    Ok(names)
}

fn entry(name: &str, available: bool) -> (String, bool) {
    (name.to_owned(), available)
}

#[test]
fn saved_and_opened_documents_are_listed_newest_first_without_duplicates() -> Outcome {
    let mut editor = saved("First")?;
    editor.command(F::New);
    editor.add();
    editor.save_as("Second");
    editor.settle();
    assert_eq!(
        listed(&mut editor)?,
        [entry("Second", true), entry("First", true)]
    );
    editor.open("First.fwdoc");
    assert_eq!(editor.studio.status, "That file is already open");
    assert_eq!(
        listed(&mut editor)?,
        [entry("First", true), entry("Second", true)]
    );
    Ok(())
}

#[test]
fn the_list_survives_a_restart_and_marks_files_that_moved() -> Outcome {
    let editor = saved("Kept")?;
    let scratch = editor.scratch;
    let path = scratch.file("Kept.fwdoc");
    fs::rename(&path, scratch.file("Moved.fwdoc"))?;
    let mut editor = started(scratch)?;
    assert_eq!(listed(&mut editor)?, [entry("Kept", false)]);
    Ok(())
}

#[test]
fn a_failed_or_cancelled_open_is_not_listed() -> Outcome {
    let mut editor = started(Scratch::new()?)?;
    fs::write(editor.scratch.file("Broken.fwdoc"), "not a document")?;
    editor.open("Broken.fwdoc");
    editor.act(Action::Cancel);
    editor.command(F::Open);
    editor.settle();
    editor.act(Action::Cancel);
    assert!(listed(&mut editor)?.is_empty());
    Ok(())
}

#[test]
fn a_damaged_list_does_not_stop_the_editor() -> Outcome {
    let scratch = Scratch::new()?;
    fs::write(scratch.file("recent.txt"), [0xff, 0x00])?;
    let mut editor = started(scratch)?;
    assert_eq!(
        editor.studio.status,
        "The list of recent documents could not be read"
    );
    editor.command(F::New);
    editor.add();
    editor.save_as("After");
    editor.settle();
    assert_eq!(listed(&mut editor)?, [entry("After", true)]);
    Ok(())
}

#[test]
fn the_list_is_bounded() -> Outcome {
    let scratch = Scratch::new()?;
    let mut paths = Vec::new();
    for number in 0..20 {
        let mut name = number.to_string();
        name.push_str(".fwdoc");
        paths.push(scratch.file(&name));
    }
    let file = scratch.file("recent.txt");
    crate::storage::recent::write(&file, &paths).map_err(|error| Failure(error.message()))?;
    let stored = crate::storage::recent::read(&file).map_err(|error| Failure(error.message()))?;
    assert_eq!(stored.len(), crate::storage::recent::MAX_ENTRIES);
    Ok(())
}

#[test]
fn opening_from_the_list_uses_the_ordinary_admission() -> Outcome {
    let editor = saved("Again")?;
    let mut editor = started(editor.scratch)?;
    let before = editor.documents();
    editor.command(F::Recent);
    editor.settle();
    editor.act(Action::RecentChoice(R::Open(0)));
    editor.settle();
    assert_eq!(editor.documents(), before + 1);
    assert!(editor.bound() && !editor.dirty());

    fs::write(editor.scratch.file("Again.fwdoc"), "damaged since")?;
    editor.command(F::Close);
    editor.settle();
    editor.command(F::Recent);
    editor.settle();
    editor.act(Action::RecentChoice(R::Open(0)));
    editor.settle();
    let Some(Dialog::Browse(browser)) = editor.dialog() else {
        return Err(Box::new(Failure(
            "the failure was not shown in the chooser",
        )));
    };
    assert!(browser.error().is_some());
    assert_eq!(editor.documents(), before);
    Ok(())
}

#[test]
fn removing_and_clearing_touch_the_list_and_never_the_files() -> Outcome {
    let mut editor = saved("One")?;
    editor.command(F::New);
    editor.add();
    editor.save_as("Two");
    editor.settle();
    editor.command(F::Recent);
    editor.settle();
    editor.act(Action::RecentChoice(R::Remove(0)));
    editor.act(Action::Cancel);
    editor.settle();
    assert_eq!(listed(&mut editor)?, [entry("One", true)]);
    editor.command(F::Recent);
    editor.settle();
    editor.act(Action::RecentChoice(R::Clear));
    assert!(matches!(editor.dialog(), Some(Dialog::Recent(list)) if list.items().len() == 1));
    editor.act(Action::RecentChoice(R::Clear));
    editor.act(Action::Cancel);
    editor.settle();
    assert!(listed(&mut editor)?.is_empty());
    assert!(editor.scratch.file("One.fwdoc").exists());
    assert!(editor.scratch.file("Two.fwdoc").exists());
    Ok(())
}

#[test]
fn revert_asks_first_and_then_restores_the_file_content() -> Outcome {
    let mut editor = saved("Work")?;
    let path = editor.scratch.file("Work.fwdoc");
    let original = fs::read(&path)?;
    editor.add();
    editor.add();
    editor.autosave();
    assert_eq!(editor.drafts(), 1);
    editor.command(F::Revert);
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Revert(question)) if !question.external()));
    editor.act(Action::Default);
    assert_eq!(editor.nodes(), 3);
    editor.act(Action::Confirm);
    editor.settle();
    assert!(editor.dialog().is_none());
    assert_eq!(editor.nodes(), 1);
    assert!(!editor.dirty());
    assert!(!editor.studio.workspace.can_undo());
    assert_eq!(editor.drafts(), 0);
    assert_eq!(fs::read(&path)?, original);
    editor.add();
    assert!(editor.dirty());
    editor.autosave();
    assert_eq!(editor.drafts(), 1);
    Ok(())
}

#[test]
fn a_cancelled_revert_keeps_content_history_and_draft() -> Outcome {
    let mut editor = saved("Work")?;
    editor.add();
    editor.autosave();
    let tab = editor.studio.workspace.active;
    editor.command(F::Revert);
    editor.settle();
    editor.act(Action::Cancel);
    editor.settle();
    assert_eq!(editor.studio.workspace.active, tab);
    assert_eq!(editor.nodes(), 2);
    assert!(editor.dirty() && editor.studio.workspace.can_undo());
    assert_eq!(editor.drafts(), 1);
    Ok(())
}

#[test]
fn a_missing_or_damaged_file_leaves_the_document_as_it_was() -> Outcome {
    for content in [None, Some("frameworks-document 1\ncatalog")] {
        let mut editor = saved("Work")?;
        let path = editor.scratch.file("Work.fwdoc");
        match content {
            Some(text) => fs::write(&path, text)?,
            None => fs::remove_file(&path)?,
        }
        editor.add();
        editor.command(F::Revert);
        editor.settle();
        assert!(matches!(editor.dialog(), Some(Dialog::Notice { .. })));
        assert_eq!(editor.nodes(), 2);
        assert!(editor.dirty() && editor.studio.workspace.can_undo());
    }
    Ok(())
}

#[test]
fn an_external_change_is_named_and_a_later_one_asks_again() -> Outcome {
    let mut editor = saved("Work")?;
    let path = editor.scratch.file("Work.fwdoc");
    let original = fs::read_to_string(&path)?;
    let external = original.replacen("Event Graph", "Renamed outside", 1);
    fs::write(&path, &external)?;
    editor.add();
    editor.command(F::Revert);
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Revert(question)) if question.external()));
    let later = original.replacen("Event Graph", "Renamed again", 1);
    fs::write(&path, &later)?;
    editor.act(Action::Confirm);
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Revert(_))));
    assert_eq!(editor.nodes(), 2);
    editor.act(Action::Confirm);
    editor.settle();
    let tab = editor.studio.workspace.active;
    assert_eq!(editor.studio.workspace.label(tab), "Renamed again");
    assert_eq!(fs::read_to_string(&path)?, later);
    Ok(())
}

#[test]
fn a_file_that_became_another_document_is_refused() -> Outcome {
    let mut editor = saved("Work")?;
    let work = editor.studio.workspace.active.document();
    editor.command(F::New);
    editor.add();
    editor.save_as("Other");
    editor.settle();
    let other = fs::read(editor.scratch.file("Other.fwdoc"))?;
    fs::write(editor.scratch.file("Work.fwdoc"), other)?;
    editor.studio.workspace.activate(work);
    editor.add();
    editor.command(F::Revert);
    editor.settle();
    assert!(matches!(
        editor.dialog(),
        Some(Dialog::Notice {
            message: "That file now holds a different document. Open it instead.",
            ..
        })
    ));
    assert_eq!(editor.nodes(), 2);
    assert!(editor.dirty());
    Ok(())
}

#[test]
fn revert_waits_for_a_save_in_flight() -> Outcome {
    let mut editor = saved("Work")?;
    editor.settle();
    editor.add();
    editor.command(F::Save);
    editor.command(F::Revert);
    assert_eq!(
        editor.studio.status,
        "Wait for the save to finish before reverting"
    );
    Ok(())
}

#[test]
fn a_revert_read_that_finishes_after_an_edit_is_dropped() -> Outcome {
    let mut editor = saved("Work")?;
    editor.settle();
    editor.studio.files.pending.clear();
    editor.command(F::Revert);
    let read = editor
        .studio
        .files
        .pending
        .pop_front()
        .ok_or(Failure("no read was queued"))?;
    editor.add();
    editor.act((read.run)());
    assert!(editor.dialog().is_none());
    assert_eq!(
        editor.studio.status,
        "The document changed, so it was not reverted"
    );
    assert_eq!(editor.nodes(), 2);
    Ok(())
}

#[test]
fn a_recovered_document_bound_to_its_file_can_be_reverted() -> Outcome {
    let mut editor = saved("Work")?;
    editor.add();
    editor.autosave();
    let Editor { studio, scratch } = editor;
    drop(studio);
    let mut editor = Editor::over(scratch)?;
    drop(editor.studio.scan_drafts(false));
    editor.settle();
    editor.act(Action::Recovery(Choice::Recover(0)));
    editor.settle();
    assert_eq!(editor.nodes(), 2);
    editor.command(F::Revert);
    editor.settle();
    editor.act(Action::Confirm);
    editor.settle();
    assert_eq!(editor.nodes(), 1);
    assert_eq!(editor.drafts(), 0);
    Ok(())
}

#[test]
fn a_file_picked_twice_is_opened() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("Picked");
    editor.settle();
    editor.command(F::Open);
    editor.settle();
    let pick = |editor: &mut Editor| {
        editor.act(Action::Choose(crate::studio::files::Entry {
            folder: false,
            name: String::from("Picked.fwdoc"),
        }));
        editor.settle();
    };
    pick(&mut editor);
    assert!(matches!(editor.dialog(), Some(Dialog::Browse(_))));
    pick(&mut editor);
    assert!(editor.dialog().is_none());
    Ok(())
}
