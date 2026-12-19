//! What a document is told to differ in from a file.

use super::*;
use crate::studio::files::{Diff, DiffMsg};
use visual::graph::{DataType, Edit, Endpoint, Literal, Position};

fn compared(editor: &Editor) -> Result<&Diff, Failure> {
    match editor.dialog() {
        Some(Dialog::Diff(diff)) => Ok(diff),
        _ => Err(Failure("no comparison is open")),
    }
}

/// A saved document with one node, to which a second is added and the first
/// moved, compared with its file.
fn changed() -> Result<(Editor, String), Box<dyn std::error::Error>> {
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
    Ok((editor, before))
}

#[test]
fn what_means_something_is_told_apart_from_what_only_moved() -> Outcome {
    let (mut editor, before) = changed()?;
    let diff = compared(&editor)?;
    let shown: Vec<_> = diff
        .changes
        .iter()
        .map(|change| (change.label.as_str(), change.looks))
        .collect();
    let [(added, false), (moved, true)] = shown.as_slice() else {
        return Err(Failure("one change of each kind").into());
    };
    assert!(added.starts_with("Added · Node 2 in"), "{added}");
    assert!(moved.starts_with("Changed · Position of node 1"), "{moved}");
    // The added node is only in the document.
    assert!(diff.shown[0].node.is_none() && diff.shown[1].node.is_some());

    // The moved one says where it was and where it is.
    editor.act(Action::Diff(DiffMsg::Next));
    let diff = compared(&editor)?;
    let position = diff.facts.iter().find(|fact| fact.name == "Position");
    let position = position.ok_or("the node says where it is")?;
    assert_eq!(position.after.as_deref(), Some("640, 480"));
    assert!(position.differs());
    let title = diff.facts.iter().find(|fact| fact.name == "Node");
    assert!(title.is_some_and(|fact| !fact.differs()));
    assert_eq!(
        fs::read_to_string(editor.scratch.file("Walk.fwdoc"))?,
        before
    );
    assert!(editor.dirty());
    Ok(())
}

#[test]
fn a_comparison_owns_the_editor_until_it_is_left_or_followed() -> Outcome {
    let (mut editor, _) = changed()?;
    let revision = editor.studio.session().revision();
    editor.send(Message::Undo);
    assert_eq!(editor.studio.session().revision(), revision);
    let _ = editor.studio.view();
    editor.send(Message::DismissPopup);
    assert!(editor.dialog().is_none());

    editor.command(F::Compare);
    editor.settle();
    let there = compared(&editor)?.shown[1].node;
    editor.studio.select(None);
    editor.act(Action::Diff(DiffMsg::Go));
    assert!(editor.dialog().is_none());
    assert_eq!(editor.studio.selected(), there);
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

#[test]
fn a_change_names_the_node_as_it_is_drawn_and_says_what_an_input_takes() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::NewSample);
    editor.save_as("Sample");
    editor.settle();
    let graph = editor.studio.session().graph();
    let titled = |title: &str| {
        let mut nodes = graph.nodes();
        nodes.find(|node| node.title().contains(title))
    };
    let gone = titled("Emit died").ok_or("the sample emits")?.id();
    let compares = titled("≤").ok_or("the sample compares")?;
    let second = compares.inputs().get(1).ok_or("two inputs")?.pin;
    let input = Endpoint {
        node: compares.id(),
        pin: second,
    };
    let five = Literal::parse(DataType::Float, "5").map_err(|_| Failure("five"))?;
    for edit in [Edit::Delete(gone), Edit::Give(input, Some(five))] {
        let revision = editor.studio.session().revision();
        let editing = editor.studio.workspace.edit();
        let done = editing.and_then(|editing| editing.apply(revision, edit));
        done.map_err(|error| Failure(error.message()))?;
    }
    editor.command(F::Compare);
    editor.settle();
    let diff = compared(&editor)?;
    let labels: Vec<_> = diff.changes.iter().map(|held| &*held.label).collect();
    let removed = labels
        .iter()
        .find(|label| label.starts_with("Removed · Node"));
    assert!(
        removed.is_some_and(|label| label.ends_with("Emit died")),
        "{labels:?}"
    );
    let changed = labels
        .iter()
        .position(|label| label.starts_with("Changed · Node"));
    let changed = changed.ok_or("the given value is a change")?;
    editor.act(Action::Diff(DiffMsg::Choose(changed)));
    let diff = compared(&editor)?;
    let input = diff.facts.iter().find(|fact| fact.name == "Input B");
    let input = input.ok_or("the input is told")?;
    let said = (input.before.as_deref(), input.after.as_deref());
    assert_eq!(said, (Some("0"), Some("5")));
    Ok(())
}
