//! Graph management through the same messages the interface sends.

use super::*;
use crate::studio::files::GraphCommand as G;

fn graph(editor: &mut Editor, command: G) {
    editor.act(Action::Graph(command));
}

fn create(editor: &mut Editor, name: &str) {
    graph(editor, G::New);
    editor.act(Action::Name(name.to_owned()));
    editor.act(Action::Submit);
}

fn names(editor: &Editor) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(document) = editor.studio.workspace.document() {
        names.extend(document.graphs().map(|(_, name)| name.to_owned()));
    }
    names
}

fn saved() -> Result<Editor, Box<dyn Error>> {
    let mut editor = Editor::new()?;
    editor.studio.files = Files::new(Some(editor.scratch.path().to_path_buf()), None);
    editor.command(F::New);
    editor.add();
    editor.save_as("Graphs");
    editor.settle();
    Ok(editor)
}

#[test]
fn a_new_graph_is_named_opened_and_persisted() -> Outcome {
    let mut editor = saved()?;
    create(&mut editor, "Combat");
    assert!(editor.dialog().is_none());
    assert_eq!(names(&editor), ["Event Graph", "Combat"]);
    assert_eq!(editor.nodes(), 0);
    assert!(editor.dirty());
    editor.add();
    editor.command(F::Save);
    editor.settle();
    assert!(!editor.dirty());
    editor.command(F::Close);
    editor.settle();
    editor.open("Graphs.fwdoc");
    assert_eq!(names(&editor), ["Event Graph", "Combat"]);
    Ok(())
}

#[test]
fn a_taken_name_keeps_the_form_open_with_the_reason() -> Outcome {
    let mut editor = saved()?;
    create(&mut editor, "event graph");
    let Some(Dialog::GraphName(form)) = editor.dialog() else {
        return Err(Box::new(Failure("the form closed")));
    };
    assert!(form.error().is_some());
    assert_eq!(names(&editor), ["Event Graph"]);
    assert!(!editor.dirty());
    Ok(())
}

#[test]
fn deleting_a_graph_with_content_asks_and_enter_alone_does_not_confirm() -> Outcome {
    let mut editor = saved()?;
    create(&mut editor, "Combat");
    editor.add();
    graph(&mut editor, G::Delete(None));
    assert!(matches!(editor.dialog(), Some(Dialog::DeleteGraph { .. })));
    editor.act(Action::Default);
    assert_eq!(names(&editor), ["Event Graph", "Combat"]);
    editor.act(Action::Confirm);
    assert_eq!(names(&editor), ["Event Graph"]);
    editor.send(Message::Undo);
    assert_eq!(names(&editor), ["Event Graph", "Combat"]);
    assert_eq!(editor.nodes(), 1);
    Ok(())
}

#[test]
fn the_last_graph_cannot_be_deleted() -> Outcome {
    let mut editor = saved()?;
    graph(&mut editor, G::Delete(None));
    assert!(editor.dialog().is_none());
    assert_eq!(names(&editor), ["Event Graph"]);
    Ok(())
}

#[test]
fn rename_and_duplicate_are_undone_in_order() -> Outcome {
    let mut editor = saved()?;
    graph(&mut editor, G::Rename(None));
    editor.act(Action::Name(String::from("Main")));
    editor.act(Action::Submit);
    graph(&mut editor, G::Duplicate(None));
    assert_eq!(names(&editor), ["Main", "Main copy"]);
    editor.send(Message::Undo);
    assert_eq!(names(&editor), ["Main"]);
    editor.send(Message::Undo);
    assert_eq!(names(&editor), ["Event Graph"]);
    assert!(
        editor.dirty(),
        "the identity of the undone copy stays spent"
    );
    Ok(())
}

#[test]
fn a_message_addressed_to_a_deleted_graph_changes_nothing() -> Outcome {
    let mut editor = saved()?;
    create(&mut editor, "Short lived");
    let tab = editor.studio.workspace.active;
    let revision = editor.studio.session().revision();
    graph(&mut editor, G::Delete(None));
    editor.send(Message::Commit(
        tab,
        revision,
        Edit::Add(Kind::Health, visual::graph::Position::new(0, 0)),
    ));
    assert_eq!(editor.nodes(), 1);
    editor.send(Message::Undo);
    assert_eq!(editor.nodes(), 0);
    editor.send(Message::Commit(
        tab,
        revision,
        Edit::Add(Kind::Health, visual::graph::Position::new(0, 0)),
    ));
    assert_eq!(editor.nodes(), 0);
    Ok(())
}

#[test]
fn a_graph_created_while_a_save_is_in_flight_stays_unsaved() -> Outcome {
    let mut editor = saved()?;
    editor.add();
    editor.command(F::Save);
    create(&mut editor, "Late");
    editor.settle();
    assert!(editor.dirty());
    editor.send(Message::Undo);
    assert!(
        editor.dirty(),
        "the identity of the undone graph stays spent"
    );
    Ok(())
}

#[test]
fn updating_a_format_one_file_asks_first_and_keeps_a_verified_copy() -> Outcome {
    let mut editor = saved()?;
    let path = editor.scratch.file("Graphs.fwdoc");
    let original = fs::read(&path)?;
    create(&mut editor, "Gone");
    graph(&mut editor, G::Delete(None));
    editor.command(F::Save);
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Upgrade { .. })));
    assert_eq!(fs::read(&path)?, original);
    editor.act(Action::Cancel);
    assert_eq!(fs::read(&path)?, original);

    editor.command(F::Save);
    editor.settle();
    editor.act(Action::Confirm);
    editor.settle();
    assert!(editor.dialog().is_none());
    assert!(fs::read_to_string(&path)?.starts_with("frameworks-document 2\n"));
    assert_eq!(fs::read(editor.scratch.file("Graphs.v1.bak"))?, original);

    // The file is already in the newer format, so the next save does not ask.
    editor.add();
    editor.command(F::Save);
    editor.settle();
    assert!(editor.dialog().is_none());
    assert!(!editor.dirty());
    Ok(())
}

#[test]
fn declarations_in_a_format_two_file_ask_again_and_keep_that_version() -> Outcome {
    use crate::studio::declare::{Act, NewSymbol};
    let mut editor = saved()?;
    let path = editor.scratch.file("Graphs.fwdoc");
    let first = fs::read(&path)?;
    create(&mut editor, "Gone");
    graph(&mut editor, G::Delete(None));
    editor.command(F::Save);
    editor.settle();
    editor.act(Action::Confirm);
    editor.settle();
    let second = fs::read(&path)?;
    assert!(second.starts_with(b"frameworks-document 2\n"));

    editor.send(Message::Declare(Act::Create(NewSymbol::Member)));
    editor.command(F::Save);
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Upgrade { .. })));
    assert_eq!(fs::read(&path)?, second);
    editor.act(Action::Confirm);
    editor.settle();
    assert!(editor.dialog().is_none());
    assert!(fs::read_to_string(&path)?.starts_with("frameworks-document 3\n"));
    assert_eq!(fs::read(editor.scratch.file("Graphs.v2.bak"))?, second);
    assert_eq!(fs::read(editor.scratch.file("Graphs.v1.bak"))?, first);
    Ok(())
}

#[test]
fn two_nodes_are_selected_and_connected_without_the_pointer() -> Outcome {
    let mut editor = saved()?;
    create(&mut editor, "Keys");
    for kind in [Kind::Health, Kind::SetHealth] {
        editor.send(Message::Add(kind));
    }
    editor.send(Message::Select(None));
    editor.send(Message::CycleNode(false, false));
    assert_eq!(editor.studio.selection.len(), 1);
    editor.send(Message::CycleNode(false, true));
    assert_eq!(editor.studio.selection.len(), 2);
    editor.act(Action::OfferConnections);
    let Some(Dialog::Connect(list)) = editor.dialog() else {
        return Err(Box::new(Failure("no connections were offered")));
    };
    assert!(!list.offers().is_empty());
    editor.act(Action::Default);
    assert_eq!(editor.studio.session().graph().edges().count(), 0);
    editor.act(Action::Connect(0));
    assert!(editor.dialog().is_none());
    assert_eq!(editor.studio.session().graph().edges().count(), 1);
    Ok(())
}

#[test]
fn a_connection_offer_does_not_apply_to_a_graph_that_changed() -> Outcome {
    let mut editor = saved()?;
    create(&mut editor, "Keys");
    for kind in [Kind::Health, Kind::SetHealth] {
        editor.send(Message::Add(kind));
    }
    editor.send(Message::SelectAll);
    editor.act(Action::OfferConnections);
    let revision = editor.studio.session().revision();
    let result = editor.studio.workspace.edit().and_then(|editing| {
        editing.apply(
            revision,
            Edit::Add(Kind::Branch, visual::graph::Position::new(0, 0)),
        )
    });
    assert!(result.is_ok());
    editor.act(Action::Connect(0));
    assert_eq!(editor.studio.session().graph().edges().count(), 0);
    Ok(())
}

#[test]
fn graphs_of_a_document_are_walked_from_the_keyboard() -> Outcome {
    let mut editor = saved()?;
    create(&mut editor, "Second");
    editor.send(Message::CycleGraph(false));
    let tab = editor.studio.workspace.active;
    assert_eq!(editor.studio.workspace.label(tab), "Event Graph");
    editor.send(Message::CycleGraph(true));
    let tab = editor.studio.workspace.active;
    assert_eq!(editor.studio.workspace.label(tab), "Second");
    Ok(())
}
