//! A publication that could not be read back, and the identity of what a
//! publication covers.

use super::*;
use crate::storage::{Base, StoreError};

fn saved(name: &str) -> Result<Editor, Box<dyn Error>> {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.add();
    editor.save_as(name);
    editor.settle();
    Ok(editor)
}

/// Run the queued save for real, then deliver its receipt as `alter` leaves it.
fn deliver(editor: &mut Editor, alter: impl FnOnce(&mut super::super::Receipt)) -> Outcome {
    let work = editor
        .studio
        .files
        .pending
        .pop_front()
        .ok_or(Failure("no save was queued"))?;
    let Action::Saved(mut receipt) = (work.run)() else {
        return Err(Box::new(Failure("the queued work was not a save")));
    };
    alter(&mut receipt);
    editor.act(Action::Saved(receipt));
    Ok(())
}

fn unconfirmed(name: &str) -> Result<Editor, Box<dyn Error>> {
    let mut editor = saved(name)?;
    editor.add();
    editor.autosave();
    editor.command(F::Save);
    deliver(&mut editor, super::super::Receipt::unconfirm)?;
    editor.settle();
    Ok(editor)
}

#[test]
fn an_unconfirmed_save_keeps_the_document_dirty_with_its_history_and_draft() -> Outcome {
    let editor = unconfirmed("Held")?;
    assert!(matches!(editor.dialog(), Some(Dialog::Unverified { .. })));
    assert!(editor.dirty());
    assert!(editor.studio.session().can_undo());
    assert_eq!(editor.drafts(), 1);
    Ok(())
}

#[test]
fn a_later_confirmation_settles_the_save_and_its_draft() -> Outcome {
    let mut editor = unconfirmed("Later")?;
    editor.act(Action::Confirm);
    editor.settle();
    assert!(editor.dialog().is_none());
    assert!(!editor.dirty());
    assert_eq!(editor.drafts(), 0);
    Ok(())
}

#[test]
fn content_that_replaced_an_unconfirmed_save_is_a_conflict() -> Outcome {
    let mut editor = unconfirmed("Raced")?;
    let path = editor.scratch.file("Raced.fwdoc");
    fs::write(&path, "someone else's content")?;
    editor.act(Action::Confirm);
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Conflict { .. })));
    assert!(editor.dirty());
    assert_eq!(fs::read_to_string(&path)?, "someone else's content");
    Ok(())
}

#[test]
fn a_close_waiting_for_an_unconfirmed_save_does_not_continue() -> Outcome {
    let mut editor = saved("Closing")?;
    editor.add();
    editor.command(F::Close);
    editor.act(Action::Confirm);
    let open = editor.documents();
    deliver(&mut editor, super::super::Receipt::unconfirm)?;
    editor.settle();
    assert_eq!(editor.documents(), open);
    assert!(editor.dirty());
    editor.act(Action::Confirm);
    editor.settle();
    assert!(!editor.dirty());
    assert_eq!(editor.documents(), open, "confirming later does not close");
    Ok(())
}

#[test]
fn saving_again_asks_about_the_unconfirmed_file_first() -> Outcome {
    let mut editor = unconfirmed("Again")?;
    editor.act(Action::Cancel);
    editor.add();
    editor.command(F::Save);
    assert!(
        !editor
            .studio
            .files
            .is_saving(editor.studio.workspace.active.document())
    );
    assert!(matches!(editor.dialog(), Some(Dialog::Unverified { .. })));
    editor.act(Action::Confirm);
    editor.settle();
    assert!(editor.dirty(), "the newer edit is still unsaved");
    editor.command(F::Save);
    editor.settle();
    assert!(!editor.dirty());
    Ok(())
}

#[test]
fn a_confirmed_save_with_a_leftover_staging_file_is_saved() -> Outcome {
    let mut editor = saved("Leftover")?;
    editor.add();
    editor.command(F::Save);
    deliver(&mut editor, super::super::Receipt::leave_staging)?;
    assert!(!editor.dirty());
    assert!(editor.dialog().is_none());
    Ok(())
}

#[test]
fn undoing_an_addition_leaves_the_raised_counter_unsaved() -> Outcome {
    let mut editor = saved("Counter")?;
    let path = editor.scratch.file("Counter.fwdoc");
    let before = fs::read(&path)?;
    editor.add();
    editor.send(Message::Undo);
    assert_eq!(editor.nodes(), 1);
    assert!(editor.dirty(), "the node counter in the file would change");
    editor.command(F::Save);
    editor.settle();
    assert!(!editor.dirty());
    assert_ne!(Base::of(&fs::read(&path)?), Base::of(&before));
    Ok(())
}

#[test]
fn a_receipt_taken_before_a_counter_moved_does_not_cover_it() -> Outcome {
    let mut editor = saved("Stale")?;
    editor.add();
    editor.command(F::Save);
    editor.add();
    editor.send(Message::Undo);
    deliver(&mut editor, |_| {})?;
    assert!(editor.dirty());
    Ok(())
}

#[test]
fn redo_to_the_saved_content_is_clean_and_a_new_branch_is_not() -> Outcome {
    let mut editor = saved("Branch")?;
    editor.add();
    editor.command(F::Save);
    editor.settle();
    editor.send(Message::Undo);
    assert!(editor.dirty());
    editor.send(Message::Redo);
    assert!(!editor.dirty(), "the same bytes are clean again");
    editor.send(Message::Undo);
    editor.add();
    assert!(editor.dirty());
    Ok(())
}

#[test]
fn creating_and_undoing_a_graph_raises_the_persisted_graph_counter() -> Outcome {
    let mut editor = saved("Graphs")?;
    let key = editor.studio.workspace.active.document();
    editor
        .studio
        .workspace
        .create_graph(key, "Scratch")
        .map_err(|error| Failure(error.message()))?;
    editor.send(Message::Undo);
    assert!(editor.dirty());
    // The counter no longer follows from the graphs, which needs schema 2.
    editor.command(F::Save);
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Upgrade { .. })));
    editor.act(Action::Confirm);
    editor.settle();
    assert!(!editor.dirty());
    editor.command(F::Close);
    editor.open("Graphs.fwdoc");
    let data = editor
        .studio
        .workspace
        .document()
        .ok_or(Failure("the document did not open"))?
        .snapshot()
        .map_err(|error| Failure(error.message()))?;
    assert_eq!((data.graphs.len(), data.next_graph), (1, 2));
    Ok(())
}

#[test]
fn a_lost_verification_keeps_the_publication_unconfirmed() -> Outcome {
    let mut editor = unconfirmed("Lost")?;
    editor.act(Action::Confirm);
    editor.lose();
    assert!(editor.dirty());
    assert!(matches!(editor.dialog(), Some(Dialog::Unverified { .. })));
    assert_eq!(editor.studio.status, StoreError::Interrupted.message());
    Ok(())
}

#[test]
fn a_check_of_an_earlier_publication_does_not_settle_a_later_one() -> Outcome {
    let mut editor = unconfirmed("Twice")?;
    editor.act(Action::Confirm);
    let work = editor.studio.files.pending.pop_front();
    let earlier = (work.ok_or(Failure("no check was queued"))?.run)();
    // The same bytes are published to the same file again, again unconfirmed.
    let key = editor.studio.workspace.active.document();
    let document = editor.studio.workspace.get(key);
    let held = document.and_then(|document| document.unverified());
    let held = held.cloned().ok_or(Failure("nothing is held"))?;
    drop(
        editor
            .studio
            .hold_unverified(key, held.version, held.binding),
    );
    editor.act(earlier);
    assert!(editor.dirty(), "the later publication was never read back");
    let document = editor.studio.workspace.get(key);
    assert!(document.is_some_and(|document| document.unverified().is_some()));
    editor.act(Action::Confirm);
    editor.settle();
    assert!(!editor.dirty(), "a check of its own settles it");
    Ok(())
}
