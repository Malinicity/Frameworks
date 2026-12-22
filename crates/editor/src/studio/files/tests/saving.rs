//! Where a save goes, what it asks first, and what happens while it runs.

use super::*;

#[test]
fn cancelling_save_as_writes_nothing() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::SaveAs);
    editor.settle();
    editor.act(Action::Name(String::from("Never")));
    editor.act(Action::Cancel);
    editor.settle();
    assert!(!editor.bound());
    assert!(!editor.scratch.file("Never.fwdoc").exists());
    Ok(())
}

#[test]
fn an_occupied_destination_needs_explicit_replacement() -> Outcome {
    let mut editor = Editor::new()?;
    let file = editor.scratch.file("Taken.fwdoc");
    fs::write(&file, "not ours")?;
    editor.save_as("Taken");
    assert!(matches!(
        editor.dialog(),
        Some(Dialog::Confirm {
            expect: crate::storage::Expect::Matches(_),
            outside: false,
            ..
        })
    ));
    editor.act(Action::Cancel);
    editor.settle();
    assert_eq!(fs::read_to_string(&file)?, "not ours");
    assert!(!editor.bound());
    editor.save_as("Taken");
    editor.act(Action::Confirm);
    editor.settle();
    assert!(editor.bound());
    assert!(fs::read_to_string(&file)?.starts_with("frameworks-document "));
    Ok(())
}

#[test]
fn a_destination_outside_the_root_needs_confirmation() -> Outcome {
    let mut editor = Editor::new()?;
    let outside = Scratch::new()?;
    editor.command(F::SaveAs);
    editor.settle();
    editor.act(Action::Location(
        outside.path().to_string_lossy().into_owned(),
    ));
    editor.act(Action::Go);
    editor.settle();
    editor.act(Action::Name(String::from("Elsewhere")));
    editor.act(Action::Submit);
    assert!(matches!(
        editor.dialog(),
        Some(Dialog::Confirm {
            expect: crate::storage::Expect::Absent,
            outside: true,
            ..
        })
    ));
    assert!(!outside.file("Elsewhere.fwdoc").exists());
    editor.act(Action::Confirm);
    editor.settle();
    assert!(outside.file("Elsewhere.fwdoc").exists());
    Ok(())
}

#[test]
fn invalid_names_stay_in_the_form() -> Outcome {
    let mut editor = Editor::new()?;
    for name in ["", "   ", "..", "a/b", "a\\b", "what?"] {
        editor.command(F::SaveAs);
        editor.settle();
        editor.act(Action::Name(name.to_owned()));
        editor.act(Action::Submit);
        assert!(
            matches!(editor.dialog(), Some(Dialog::Browse(browser)) if browser.error().is_some()),
            "{name:?} was accepted"
        );
        editor.act(Action::Cancel);
    }
    Ok(())
}

#[test]
fn edits_made_while_a_save_is_in_flight_stay_dirty() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.add();
    editor.save_as("Race");
    editor.remove_node()?;
    editor.settle();
    assert!(editor.bound());
    assert!(editor.dirty());
    editor.send(Message::Undo);
    assert!(!editor.dirty());
    Ok(())
}

#[test]
fn a_second_save_waits_for_the_first() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("Once");
    editor.settle();
    editor.add();
    editor.command(F::Save);
    editor.command(F::Save);
    assert_eq!(editor.studio.files.pending.len(), 1);
    editor.settle();
    assert!(!editor.dirty());
    Ok(())
}

#[test]
fn save_all_writes_bound_documents_and_asks_for_unbound_ones() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("Bound");
    editor.settle();
    editor.add();
    editor.command(F::New);
    editor.add();
    editor.command(F::SaveAll);
    editor.settle();
    let Some(Dialog::Browse(browser)) = editor.dialog() else {
        return Err(Box::new(Failure(
            "the unbound document was not offered a path",
        )));
    };
    assert!(browser.name().starts_with("Untitled"));
    editor.act(Action::Name(String::from("Second")));
    editor.act(Action::Submit);
    editor.settle();
    assert!(
        editor
            .studio
            .workspace
            .documents()
            .iter()
            .all(|document| !document.is_dirty())
    );
    Ok(())
}
