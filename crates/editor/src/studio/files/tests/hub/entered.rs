//! Once a project is in: what it takes, focusing it, closing and leaving it.

use super::*;

#[test]
fn a_project_without_documents_takes_nothing_for_the_example() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = bare_game(&scratch, "Quest")?;
    let mut editor = at_home(scratch)?;
    ask(&mut editor, &dir);
    assert_eq!(screen(&editor), Screen::Workspace);
    assert!(editor.studio.bare());
    editor.add();
    assert_eq!(
        editor.studio.status,
        "This project has no visual documents · open or create one"
    );
    assert!(!editor.studio.workspace.documents()[0].is_dirty());
    assert!(!editor.studio.reference.read_kept());
    editor.command(F::New);
    assert!(!editor.studio.bare());
    assert_eq!(count(&editor), 1);
    assert!(editor.studio.reference.read_kept());
    // Asking for the project in use again hides nothing that is open in it.
    editor.add();
    hub(&mut editor, Msg::Home);
    ask(&mut editor, &dir);
    assert!(!editor.studio.bare());
    assert!(editor.studio.workspace.documents()[0].is_dirty());
    Ok(())
}

#[test]
fn the_project_in_use_is_focused_without_reading_it_again() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = game(&scratch, "Quest")?;
    let mut editor = at_home(scratch)?;
    ask(&mut editor, &dir);
    editor.add();
    hub(&mut editor, Msg::Home);
    ask(&mut editor, &dir);
    assert_eq!(screen(&editor), Screen::Workspace);
    assert_eq!(count(&editor), 1);
    assert!(editor.studio.workspace.documents()[0].is_dirty());
    Ok(())
}

#[test]
fn a_document_with_the_identity_of_another_is_said() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = game(&scratch, "Quest")?;
    fs::write(dir.join("Copy.fwdoc"), document(7)?)?;
    let mut editor = at_home(scratch)?;
    ask(&mut editor, &dir);
    editor.open("Copy.fwdoc");
    assert_eq!(count(&editor), 2);
    assert_eq!(
        editor.studio.status,
        "Another open document has the same identity · see Output"
    );
    assert!(!editor.studio.build.lines.is_empty());
    Ok(())
}

#[test]
fn another_project_waits_for_the_one_in_use_to_be_closed() -> Outcome {
    let scratch = Scratch::new()?;
    let first = game(&scratch, "First")?;
    let second = bare_game(&scratch, "Second")?;
    let mut editor = at_home(scratch)?;
    ask(&mut editor, &first);
    editor.add();
    ask(&mut editor, &second);
    assert!(matches!(editor.dialog(), Some(Dialog::Unsaved { .. })));
    editor.act(Action::Cancel);
    editor.settle();
    assert!(open_in(&editor, &first));
    assert_eq!(screen(&editor), Screen::Workspace);

    ask(&mut editor, &second);
    editor.act(Action::Discard);
    editor.settle();
    assert!(open_in(&editor, &second));
    assert!(editor.studio.bare());
    Ok(())
}

#[test]
fn closing_the_project_ends_at_home_with_the_rest_to_resume() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = game(&scratch, "Quest")?;
    let mut editor = at_home(scratch)?;
    ask(&mut editor, &dir);
    editor.command(F::New);
    editor.settle();
    editor.command(F::CloseProject);
    editor.settle();
    assert_eq!(screen(&editor), HOME);
    assert_eq!(editor.studio.project_path(), None);
    assert_eq!(count(&editor), 1);
    hub(&mut editor, Msg::Resume);
    assert_eq!(screen(&editor), Screen::Workspace);
    Ok(())
}
#[test]
fn an_entry_open_from_outside_the_project_keeps_it_out() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = game(&scratch, "Quest")?;
    let linked = scratch.file("Linked.fwdoc");
    fs::hard_link(dir.join("graphs/main.fwdoc"), &linked)?;
    let mut editor = at_home(scratch)?;
    hub(&mut editor, Msg::Resume);
    editor.open("Linked.fwdoc");
    ask(&mut editor, &dir);
    assert_eq!(screen(&editor), HOME);
    assert_eq!(editor.studio.project_path(), None);
    let Shown::Refused { path, why } = editor.studio.hub.shown() else {
        return Err(Box::new(Failure("the project was not refused")));
    };
    assert!(same(Some(path), &dir.join("graphs/main.fwdoc")));
    assert!(why.starts_with("The document is open from outside the project"));
    Ok(())
}
