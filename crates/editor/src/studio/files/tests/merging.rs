//! Merging changes written to a document's file by another program.

use super::*;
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
    let path = editor.scratch.file(NAME);
    let data = visual::document::decode(&fs::read_to_string(&path)?)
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
    fs::write(&path, text)?;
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
