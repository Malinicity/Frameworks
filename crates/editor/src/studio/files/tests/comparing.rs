//! What a document is told to differ in from a file.

use super::*;
use crate::studio::navigate::Nav;
use visual::graph::{Edit, Position};

fn rows(editor: &Editor) -> Vec<&str> {
    let hits = editor.studio.search_hits().iter();
    hits.map(|hit| hit.label.trim()).collect()
}

#[test]
fn what_means_something_is_told_apart_from_what_only_moved() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.add();
    let first = editor.studio.selected().ok_or("nothing was added")?;
    editor.save_as("Walk");
    editor.settle();
    let before = fs::read_to_string(editor.scratch.file("Walk.fwdoc"))?;
    editor.add();
    let revision = editor.studio.session().revision();
    let editing = editor.studio.workspace.edit();
    let moved = Edit::Move(first, Position::new(640, 480));
    let done = editing.and_then(|editing| editing.apply(revision, moved));
    done.map_err(|error| Failure(error.message()))?;
    editor.command(F::Compare);
    editor.settle();
    let shown = rows(&editor);
    assert_eq!(shown.len(), 4, "{shown:?}");
    assert!(shown.iter().any(|row| row.starts_with("Added · Node 2 in")));
    assert!(
        shown
            .iter()
            .any(|row| row.starts_with("Changed · Position of node 1"))
    );
    editor.send(Message::Nav(Nav::Reveal(1)));
    assert_eq!(
        fs::read_to_string(editor.scratch.file("Walk.fwdoc"))?,
        before
    );
    assert!(editor.dirty());
    Ok(())
}

#[test]
fn another_document_is_not_another_version() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("One");
    editor.settle();
    editor.command(F::New);
    editor.save_as("Two");
    editor.settle();
    editor.command(F::CompareWith);
    editor.settle();
    editor.act(Action::Name(String::from("One.fwdoc")));
    editor.act(Action::Submit);
    editor.settle();
    assert!(
        editor
            .studio
            .status
            .starts_with("That file holds a different document")
    );
    Ok(())
}
