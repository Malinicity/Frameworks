//! Closing tabs, documents and the application with unsaved changes.

use super::*;
use crate::caption;
use crate::studio::App;
use crate::studio::files::GraphCommand;

#[test]
fn closing_a_dirty_document_offers_cancel_discard_and_save() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.add();
    let tab = editor.studio.workspace.active;
    editor.send(Message::CloseGraph(tab));
    assert!(matches!(
        editor.dialog(),
        Some(Dialog::Unsaved {
            after: After::Close,
            ..
        })
    ));
    editor.act(Action::Cancel);
    assert_eq!(editor.documents(), 2);
    assert!(editor.dirty());

    editor.command(F::Close);
    editor.act(Action::Confirm);
    editor.act(Action::Name(String::from("Kept")));
    editor.act(Action::Submit);
    editor.settle();
    assert_eq!(editor.documents(), 1);
    assert!(editor.scratch.file("Kept.fwdoc").exists());

    editor.command(F::New);
    editor.add();
    editor.command(F::Close);
    editor.act(Action::Discard);
    assert_eq!(editor.documents(), 1);
    assert!(editor.dialog().is_none());
    Ok(())
}

#[test]
fn closing_one_of_several_tabs_keeps_the_document_open() -> Outcome {
    let mut editor = Editor::new()?;
    let first = editor.studio.workspace.active;
    editor.act(Action::Graph(GraphCommand::New));
    editor.act(Action::Name(String::from("Second")));
    editor.act(Action::Submit);
    editor.send(Message::CloseGraph(first));
    assert!(editor.dialog().is_none());
    assert_eq!(editor.studio.workspace.tabs().len(), 1);
    assert!(editor.dirty());
    Ok(())
}

#[test]
fn exit_asks_for_every_dirty_document_and_cancel_keeps_them_all() -> Outcome {
    let mut editor = Editor::new()?;
    editor.add();
    editor.command(F::New);
    editor.add();
    editor.command(F::Exit);
    let first = match editor.dialog() {
        Some(Dialog::Unsaved {
            key,
            after: After::Exit,
        }) => *key,
        _ => {
            return Err(Box::new(Failure(
                "exit did not ask about the first document",
            )));
        }
    };
    editor.command(F::Exit);
    assert!(matches!(
        editor.dialog(),
        Some(Dialog::Unsaved { key, .. }) if *key == first
    ));
    editor.act(Action::Discard);
    let second = match editor.dialog() {
        Some(Dialog::Unsaved {
            key,
            after: After::Exit,
        }) => *key,
        _ => {
            return Err(Box::new(Failure(
                "exit did not ask about the second document",
            )));
        }
    };
    assert_ne!(first, second);
    editor.act(Action::Cancel);
    assert!(editor.dialog().is_none());
    assert_eq!(editor.documents(), 2);
    assert!(
        editor
            .studio
            .workspace
            .documents()
            .iter()
            .all(|document| document.is_dirty())
    );
    assert!(editor.studio.files.discarded.is_empty());
    Ok(())
}

#[test]
fn a_failed_save_during_exit_stops_the_exit() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("Vanishing");
    editor.settle();
    let file = editor.scratch.file("Vanishing.fwdoc");
    fs::remove_file(&file)?;
    fs::create_dir(&file)?;
    editor.add();
    editor.command(F::Exit);
    editor.act(Action::Confirm);
    editor.settle();
    assert!(matches!(
        editor.dialog(),
        Some(Dialog::Notice { .. } | Dialog::Conflict { .. })
    ));
    assert!(editor.dirty());
    Ok(())
}

#[test]
fn cancelling_a_close_keeps_the_selection() -> Outcome {
    let mut editor = Editor::new()?;
    editor.add();
    let selected = editor.studio.selection.clone();
    assert!(!selected.is_empty());
    editor.command(F::Exit);
    editor.act(Action::Cancel);
    assert_eq!(editor.studio.selection, selected);
    editor.command(F::Close);
    editor.act(Action::Cancel);
    assert_eq!(editor.studio.selection, selected);
    Ok(())
}

#[test]
fn enter_saves_from_the_unsaved_dialog() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("Entered");
    editor.settle();
    editor.add();
    editor.command(F::Close);
    editor.act(Action::Default);
    editor.settle();
    assert!(editor.dialog().is_none());
    assert!(editor.scratch.file("Entered.fwdoc").exists());
    assert!(
        !editor
            .studio
            .workspace
            .documents()
            .iter()
            .any(|document| document.is_dirty())
    );
    Ok(())
}

#[test]
fn messages_for_a_closed_document_cannot_reach_another_one() -> Outcome {
    let mut editor = Editor::new()?;
    let stale = editor.studio.workspace.active;
    let revision = editor.studio.session().revision();
    editor.command(F::Close);
    let nodes = editor.nodes();
    editor.send(Message::Commit(
        stale,
        revision,
        Edit::Add(Kind::Health, visual::graph::Position::new(0, 0)),
    ));
    assert_eq!(editor.nodes(), nodes);
    assert_eq!(editor.studio.status, GraphError::StaleRevision.message());
    Ok(())
}

#[test]
fn the_clipboard_crosses_documents() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.add();
    editor.send(Message::Add(Kind::Print));
    editor.send(Message::SelectAll);
    editor.send(Message::Copy);
    editor.command(F::New);
    assert_eq!(editor.nodes(), 0);
    editor.send(Message::Paste(None));
    assert_eq!(editor.nodes(), 2);
    Ok(())
}

#[test]
fn tab_reaches_every_button_of_a_decision_and_enter_activates_it() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.add();
    let documents = editor.documents();
    editor.command(F::Close);
    let mut seen = Vec::new();
    for _ in 0..3 {
        editor.send(Message::FocusStep(false));
        seen.push(editor.studio.files.focused());
    }
    assert_eq!(
        seen,
        [
            Some(Control::Discard),
            Some(Control::Confirm),
            Some(Control::Cancel)
        ]
    );
    editor.send(Message::FocusStep(false));
    assert_eq!(editor.studio.files.focused(), Some(Control::Discard));
    editor.send(Message::FocusStep(true));
    assert_eq!(editor.studio.files.focused(), Some(Control::Cancel));
    editor.act(Action::Default);
    editor.settle();
    assert!(editor.studio.files.dialog.is_none());
    assert_eq!(editor.documents(), documents);
    assert_eq!(editor.studio.files.focused(), None);
    Ok(())
}

#[test]
fn focus_does_not_carry_from_one_decision_to_the_next() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.add();
    editor.command(F::Close);
    editor.send(Message::FocusStep(false));
    editor.act(Action::Cancel);
    editor.command(F::Close);
    assert_eq!(editor.studio.files.focused(), None);
    Ok(())
}

#[test]
fn a_report_queued_behind_another_decision_stops_the_exit_until_it_is_decided() -> Outcome {
    let mut editor = Editor::new()?;
    let root = editor.scratch.file("Game");
    editor.studio.files.ask(Dialog::Notice {
        title: "Said first",
        message: "",
        path: String::new(),
    });
    let report = crate::studio::welcome::Pending::waiting(&root);
    editor.studio.files.notice(Dialog::Report(Box::new(report)));
    // Only the project being left counts when one is closed.
    let other = editor.scratch.file("Other");
    assert!(!editor.studio.files.report_waits(Some(&other)));
    assert!(matches!(editor.dialog(), Some(Dialog::Notice { .. })));

    editor.command(F::Exit);
    assert!(matches!(editor.dialog(), Some(Dialog::Report(_))));
    assert!(editor.studio.status.contains("before exiting"));
    // Continue Without Report: the notice it went ahead of comes back.
    editor.act(Action::Cancel);
    assert!(matches!(editor.dialog(), Some(Dialog::Notice { .. })));
    Ok(())
}

#[test]
fn closing_from_the_bar_of_the_window_asks_as_exit_does() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.add();
    let Editor {
        studio,
        scratch: _scratch,
    } = editor;
    let mut app = App::Ready(Box::new(studio));
    drop(app.update(Message::Caption(caption::Action::Close)));
    let App::Ready(studio) = &app else {
        return Err(Failure("the editor stopped").into());
    };
    assert!(matches!(
        studio.files.dialog,
        Some(Dialog::Unsaved {
            after: After::Exit,
            ..
        })
    ));
    Ok(())
}
