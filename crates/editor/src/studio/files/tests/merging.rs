//! Merging changes written to a document's file by another program.

use super::drafts::crashed_with_changes;
use super::*;
use crate::studio::files::recovery::Choice;
use visual::authoring::{Authoring, Refactor};
use visual::graph::DataType;
use visual::semantic::Scope;

const NAME: &str = "Shared.fwdoc";

fn saved() -> Result<Editor, Box<dyn Error>> {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.add();
    editor.save_as("Shared");
    editor.settle();
    Ok(editor)
}

/// Rewrite the saved file as another program would, after `change`.
fn outside(editor: &Editor, change: &Refactor) -> Outcome {
    rewrite(&editor.scratch.file(NAME), change)
}

fn rewrite(path: &std::path::Path, change: &Refactor) -> Outcome {
    let data = visual::document::decode(&fs::read_to_string(path)?)
        .map_err(|_| Failure("the saved file did not decode"))?;
    let mut other =
        Authoring::restore(&data).map_err(|_| Failure("the saved file was not admitted"))?;
    let plan = other
        .plan(change)
        .map_err(|error| Failure(error.message()))?;
    other
        .commit(plan)
        .map_err(|error| Failure(error.message()))?;
    let text = visual::document::encode(&other.snapshot().map_err(|e| Failure(e.message()))?)
        .map_err(|_| Failure("the changed document did not encode"))?;
    fs::write(path, text)?;
    Ok(())
}

fn variable() -> Refactor {
    Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Integer,
    }
}

fn variables(editor: &Editor) -> usize {
    let document = editor.studio.workspace.document();
    document.map_or(0, |d| d.authoring().symbols().variables.len())
}

fn review(editor: &mut Editor) {
    editor.command(F::Merge);
    editor.settle();
}

#[test]
fn outside_changes_are_reviewed_applied_as_one_step_and_saved() -> Outcome {
    let mut editor = saved()?;
    outside(&editor, &variable())?;
    review(&mut editor);
    let Some(Dialog::Merge(pending)) = editor.dialog() else {
        return Err(Box::new(Failure("the review did not open")));
    };
    assert_eq!(pending.incoming.len(), 1);
    assert!(pending.clashes.is_empty());
    assert_eq!(variables(&editor), 0);
    assert!(!editor.dirty());

    editor.act(Action::Confirm);
    editor.settle();
    assert_eq!(variables(&editor), 1);
    assert!(editor.dirty());

    editor.command(F::Save);
    editor.settle();
    assert!(editor.dialog().is_none());
    assert!(!editor.dirty());
    Ok(())
}

#[test]
fn an_undone_merge_no_longer_counts_as_having_seen_the_file() -> Outcome {
    let mut editor = saved()?;
    outside(&editor, &variable())?;
    review(&mut editor);
    editor.act(Action::Confirm);
    editor.settle();
    let written = fs::read(editor.scratch.file(NAME))?;

    editor.send(Message::Undo);
    assert_eq!(variables(&editor), 0);
    editor.add();
    editor.command(F::Save);
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Conflict { .. })));
    assert_eq!(fs::read(editor.scratch.file(NAME))?, written);
    Ok(())
}

#[test]
fn cancelling_the_review_changes_nothing() -> Outcome {
    let mut editor = saved()?;
    outside(&editor, &variable())?;
    review(&mut editor);
    editor.act(Action::Cancel);
    assert_eq!(variables(&editor), 0);
    assert!(!editor.dirty());
    Ok(())
}

#[test]
fn an_unchanged_file_opens_no_review() -> Outcome {
    let mut editor = saved()?;
    review(&mut editor);
    assert!(editor.dialog().is_none());
    assert_eq!(
        editor.studio.status,
        "No other program has changed the file"
    );
    Ok(())
}

#[test]
fn an_incoming_declaration_is_named_when_both_sides_took_the_same_identity() -> Outcome {
    let mut editor = saved()?;
    outside(&editor, &variable())?;
    editor.send(Message::Declare(crate::studio::declare::Act::Create(
        crate::studio::declare::NewSymbol::Structure,
    )));
    review(&mut editor);
    let Some(Dialog::Merge(pending)) = editor.dialog() else {
        return Err(Box::new(Failure("the review did not open")));
    };
    assert_eq!(pending.incoming, ["Added · Declaration variable"]);
    Ok(())
}

#[test]
fn a_second_merge_waits_until_the_first_is_saved() -> Outcome {
    let mut editor = saved()?;
    outside(&editor, &variable())?;
    review(&mut editor);
    editor.act(Action::Confirm);
    editor.settle();
    outside(&editor, &Refactor::CreateStructure)?;
    review(&mut editor);
    assert!(matches!(editor.dialog(), Some(Dialog::Notice { .. })));
    assert_eq!(
        editor.studio.status,
        "Save the merged changes before merging the file again"
    );
    Ok(())
}

#[test]
fn a_reviewed_change_is_shown_in_the_document_without_merging() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.send(Message::Declare(crate::studio::declare::Act::Create(
        crate::studio::declare::NewSymbol::Member,
    )));
    let Some(document) = editor.studio.workspace.document() else {
        return Err(Box::new(Failure("no document is open")));
    };
    let Some(id) = document.authoring().symbols().variables.first() else {
        return Err(Box::new(Failure("the variable was not created")));
    };
    let id = id.id;
    editor.save_as("Shared");
    editor.settle();
    editor.send(Message::Declare(crate::studio::declare::Act::Create(
        crate::studio::declare::NewSymbol::Structure,
    )));
    editor.send(Message::Undo);
    editor.command(F::Save);
    editor.settle();
    let value = visual::graph::Literal::Integer(7);
    outside(&editor, &Refactor::SetDefault { id, value })?;
    review(&mut editor);

    editor.act(Action::MergeShow(0));
    assert!(editor.dialog().is_none());
    assert_eq!(editor.studio.declarations.selected(), Some(id));
    assert!(!editor.dirty());
    Ok(())
}

#[test]
fn a_file_that_changes_again_during_the_review_is_not_merged() -> Outcome {
    let mut editor = saved()?;
    outside(&editor, &variable())?;
    review(&mut editor);
    outside(&editor, &variable())?;
    let written = fs::read(editor.scratch.file(NAME))?;
    editor.act(Action::Confirm);
    editor.settle();
    assert_eq!(variables(&editor), 0);
    assert!(!editor.dirty());
    assert!(matches!(editor.dialog(), Some(Dialog::Notice { .. })));
    assert_eq!(fs::read(editor.scratch.file(NAME))?, written);
    Ok(())
}

/// A saved document whose second graph was deleted here while another program
/// added a node to it.
fn losing() -> Result<Editor, Box<dyn Error>> {
    let mut editor = saved()?;
    let key = editor.studio.workspace.active.document();
    let created = editor.studio.workspace.create_graph(key, "Scratch");
    created.map_err(|error| Failure(error.message()))?;
    editor.command(F::Save);
    editor.settle();
    let path = editor.scratch.file(NAME);
    let data = visual::document::decode(&fs::read_to_string(&path)?)
        .map_err(|_| Failure("the saved file did not decode"))?;
    let mut other =
        Authoring::restore(&data).map_err(|_| Failure("the saved file was not admitted"))?;
    let scratch = other.graphs().find(|(_, name)| *name == "Scratch");
    let (graph, _) = scratch.ok_or(Failure("the graph was not saved"))?;
    let kind = visual::graph::Kind::Print;
    other
        .place(graph, kind, visual::graph::Position::new(0, 0))
        .map_err(|error| Failure(error.message()))?;
    let text = visual::document::encode(&other.snapshot().map_err(|e| Failure(e.message()))?)
        .map_err(|_| Failure("the changed document did not encode"))?;
    fs::write(&path, text)?;
    let deleted = editor
        .studio
        .workspace
        .delete_graph(editor.studio.workspace.active);
    deleted.map_err(|error| Failure(error.message()))?;
    review(&mut editor);
    Ok(editor)
}

fn graphs(editor: &Editor) -> usize {
    let document = editor.studio.workspace.document();
    document.map_or(0, |d| d.authoring().graphs().count())
}

#[test]
fn a_merge_that_removes_more_than_was_deleted_names_it_and_asks_again() -> Outcome {
    let mut editor = losing()?;
    let Some(Dialog::Merge(pending)) = editor.dialog() else {
        return Err(Box::new(Failure("the review did not open")));
    };
    assert_eq!(pending.losses, ["Node 1 in Scratch"]);
    editor.act(Action::Confirm);
    editor.settle();
    assert!(
        matches!(editor.dialog(), Some(Dialog::Merge(review)) if review.acknowledged),
        "the first confirmation only acknowledges the losses"
    );
    assert_eq!(graphs(&editor), 1);
    Ok(())
}

#[test]
fn cancelling_after_the_losses_were_shown_changes_nothing() -> Outcome {
    let mut editor = losing()?;
    let before = editor.studio.workspace.document().map(|d| d.version());
    editor.act(Action::Confirm);
    editor.settle();
    editor.act(Action::Cancel);
    let after = editor.studio.workspace.document().map(|d| d.version());
    assert_eq!(before, after);
    assert_eq!(editor.studio.status, "Merge cancelled");
    Ok(())
}

#[test]
fn choosing_the_other_side_withdraws_the_acknowledgement() -> Outcome {
    let mut editor = losing()?;
    editor.act(Action::Confirm);
    editor.settle();
    editor.act(Action::MergeSide(0));
    let Some(Dialog::Merge(pending)) = editor.dialog() else {
        return Err(Box::new(Failure("the review closed")));
    };
    assert!(!pending.acknowledged);
    assert!(pending.losses.is_empty());
    editor.act(Action::Confirm);
    editor.settle();
    assert_eq!(graphs(&editor), 2);
    Ok(())
}

#[test]
fn a_merge_after_recovery_keeps_the_recovered_work() -> Outcome {
    let scratch = crashed_with_changes()?;
    let file = scratch.file("Work.fwdoc");
    let mut editor = Editor::over(scratch)?;
    drop(editor.studio.scan_drafts(false));
    editor.settle();
    editor.act(Action::Recovery(Choice::Recover(0)));
    editor.settle();
    assert!(editor.bound() && editor.dirty());
    let (nodes, held) = (editor.nodes(), variables(&editor));

    rewrite(&file, &variable())?;
    review(&mut editor);
    let Some(Dialog::Merge(pending)) = editor.dialog() else {
        return Err(Box::new(Failure("the review did not open")));
    };
    assert_eq!(pending.incoming, ["Added · Declaration variable"]);
    assert!(pending.clashes.is_empty());

    editor.act(Action::Confirm);
    editor.settle();
    assert_eq!(editor.nodes(), nodes);
    assert_eq!(variables(&editor), held + 1);
    Ok(())
}
