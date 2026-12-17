//! Interleavings of background operations that must not touch each other.

use super::*;
use crate::storage::StoreError;

fn without_drafts() -> Result<Editor, Box<dyn Error>> {
    let mut editor = Editor::new()?;
    editor.studio.files = Files::new(Some(editor.scratch.path().to_path_buf()), None);
    Ok(editor)
}

fn saved(name: &str) -> Result<Editor, Box<dyn Error>> {
    let mut editor = without_drafts()?;
    editor.command(F::New);
    editor.add();
    editor.save_as(name);
    editor.settle();
    Ok(editor)
}

#[test]
fn a_lost_save_worker_settles_only_its_own_save() -> Outcome {
    let mut editor = saved("First")?;
    let first = editor.studio.workspace.active;
    editor.command(F::New);
    editor.add();
    editor.save_as("Second");
    editor.settle();
    let second = editor.studio.workspace.active;
    editor.add();
    editor.command(F::Save);
    editor.studio.workspace.open(first);
    editor.add();
    editor.command(F::Save);
    editor.lose();
    assert!(!editor.studio.files.is_saving(second.document()));
    assert!(editor.studio.files.is_saving(first.document()));
    assert!(matches!(
        editor.dialog(),
        Some(Dialog::Notice { message, .. }) if *message == StoreError::Interrupted.message()
    ));
    editor.act(Action::Cancel);
    editor.settle();
    let dirty = |editor: &Editor, key| {
        let document = editor.studio.workspace.get(key);
        document.is_some_and(|document| document.is_dirty())
    };
    assert!(!dirty(&editor, first.document()));
    assert!(dirty(&editor, second.document()));
    Ok(())
}

#[test]
fn a_receipt_from_an_operation_already_settled_is_ignored() -> Outcome {
    let mut editor = saved("Once")?;
    editor.add();
    editor.command(F::Save);
    let work = editor
        .studio
        .files
        .pending
        .pop_front()
        .ok_or(Failure("no save was queued"))?;
    editor.act(work.lost);
    editor.act(Action::Cancel);
    editor.act((work.run)());
    assert!(editor.dirty());
    assert!(editor.dialog().is_none());
    Ok(())
}

#[test]
fn a_lost_listing_is_reported_in_its_own_chooser() -> Outcome {
    let mut editor = without_drafts()?;
    editor.command(F::Open);
    editor.lose();
    let Some(Dialog::Browse(browser)) = editor.dialog() else {
        return Err(Box::new(Failure("the chooser closed")));
    };
    assert_eq!(
        browser.error().map(|(message, _)| message),
        Some(StoreError::Interrupted.message())
    );
    Ok(())
}

#[test]
fn two_documents_cannot_take_the_same_new_file_at_once() -> Outcome {
    let mut editor = without_drafts()?;
    editor.command(F::New);
    editor.add();
    editor.settle();
    editor.save_as("Shared");
    editor.command(F::New);
    editor.add();
    let second = editor.studio.workspace.active.document();
    editor.save_as("Shared");
    assert_eq!(
        editor.studio.status,
        "Another document is being saved to that file"
    );
    assert!(!editor.studio.files.is_saving(second));
    Ok(())
}

#[test]
fn overwriting_replaces_only_the_version_that_was_shown() -> Outcome {
    let mut editor = saved("Work")?;
    let path = editor.scratch.file("Work.fwdoc");
    editor.add();
    fs::write(&path, "first external edit")?;
    editor.command(F::Save);
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Conflict { .. })));
    fs::write(&path, "second external edit")?;
    editor.act(Action::Confirm);
    editor.settle();
    assert_eq!(fs::read_to_string(&path)?, "second external edit");
    assert!(matches!(editor.dialog(), Some(Dialog::Conflict { .. })));
    editor.act(Action::Confirm);
    editor.settle();
    assert!(!editor.dirty());
    assert!(fs::read_to_string(&path)?.starts_with("frameworks-document"));
    Ok(())
}

#[test]
fn a_replace_confirmation_does_not_cover_later_content() -> Outcome {
    let mut editor = without_drafts()?;
    let path = editor.scratch.file("Taken.fwdoc");
    fs::write(&path, "what the question was about")?;
    editor.command(F::New);
    editor.add();
    editor.save_as("Taken");
    assert!(matches!(editor.dialog(), Some(Dialog::Confirm { .. })));
    fs::write(&path, "what arrived afterwards")?;
    editor.act(Action::Confirm);
    editor.settle();
    assert_eq!(fs::read_to_string(&path)?, "what arrived afterwards");
    assert!(matches!(editor.dialog(), Some(Dialog::Conflict { .. })));
    assert!(editor.dirty());
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_hard_link_to_an_open_document_opens_that_document() -> Outcome {
    let mut editor = saved("Original")?;
    let open = editor.documents();
    fs::hard_link(
        editor.scratch.file("Original.fwdoc"),
        editor.scratch.file("Alias.fwdoc"),
    )?;
    editor.open("Alias.fwdoc");
    assert_eq!(editor.documents(), open);
    assert_eq!(editor.studio.status, "That file is already open");
    Ok(())
}

#[test]
fn names_windows_would_not_keep_are_refused_as_typed() -> Outcome {
    let mut editor = without_drafts()?;
    for name in [
        "trailing ",
        " leading",
        "tab\tname",
        "COM¹",
        "lpt³.fwdoc",
        "dot.",
        "  ",
    ] {
        editor.save_as(name);
        let Some(Dialog::Browse(browser)) = editor.dialog() else {
            return Err(Box::new(Failure("the name was accepted")));
        };
        assert_eq!(
            browser.error().map(|(message, _)| message),
            Some(StoreError::InvalidPath.message())
        );
        editor.act(Action::Cancel);
    }
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_busy_hard_link_to_an_open_document_is_not_a_free_destination() -> Outcome {
    let mut editor = saved("Owned")?;
    let original = editor.scratch.file("Owned.fwdoc");
    let link = editor.scratch.file("Twin.fwdoc");
    fs::hard_link(&original, &link)?;
    let bytes = fs::read(&original)?;
    editor.command(F::New);
    editor.add();
    let held = fs::File::open(&original)?;
    editor.save_as("Twin");
    let Some(Dialog::Browse(browser)) = editor.dialog() else {
        return Err(Box::new(Failure("the destination was admitted")));
    };
    assert_eq!(
        browser.error().map(|(message, _)| message),
        Some("That file is in use and could not be told apart from an open document. Try again")
    );
    drop(held);
    editor.act(Action::Submit);
    let Some(Dialog::Browse(browser)) = editor.dialog() else {
        return Err(Box::new(Failure("the alias was admitted")));
    };
    assert_eq!(
        browser.error().map(|(message, _)| message),
        Some("That file is open in another document")
    );
    editor.settle();
    assert_eq!(fs::read(&original)?, bytes);
    Ok(())
}
