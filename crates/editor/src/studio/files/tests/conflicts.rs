//! External modification of a bound file.

use super::*;

#[test]
fn an_external_change_is_a_conflict_until_the_user_decides() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("Shared");
    editor.settle();
    let file = editor.scratch.file("Shared.fwdoc");
    let external = fs::read_to_string(&file)?.replace("take_damage", "take_harm");
    fs::write(&file, &external)?;
    editor.add();
    editor.command(F::Save);
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Conflict { .. })));
    assert_eq!(fs::read_to_string(&file)?, external);
    editor.act(Action::Cancel);
    assert!(editor.dirty());
    assert_eq!(fs::read_to_string(&file)?, external);

    editor.command(F::Save);
    editor.settle();
    editor.act(Action::SaveCopy);
    editor.settle();
    editor.act(Action::Name(String::from("Mine")));
    editor.act(Action::Submit);
    editor.settle();
    assert!(!editor.dirty());
    assert_eq!(fs::read_to_string(&file)?, external);
    assert!(editor.scratch.file("Mine.fwdoc").exists());
    Ok(())
}

#[test]
fn a_conflict_can_be_overwritten_explicitly() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("Shared");
    editor.settle();
    let file = editor.scratch.file("Shared.fwdoc");
    fs::write(&file, "external")?;
    editor.add();
    editor.command(F::Save);
    editor.settle();
    editor.act(Action::Confirm);
    editor.settle();
    assert!(!editor.dirty());
    assert!(fs::read_to_string(&file)?.starts_with("frameworks-document "));
    Ok(())
}

#[test]
fn enter_never_overwrites_a_conflicting_file() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("Shared");
    editor.settle();
    let file = editor.scratch.file("Shared.fwdoc");
    fs::write(&file, "external")?;
    editor.add();
    editor.command(F::Save);
    editor.settle();
    editor.act(Action::Default);
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Conflict { .. })));
    assert_eq!(fs::read_to_string(&file)?, "external");
    Ok(())
}

#[test]
fn names_that_windows_would_not_create_as_typed_stay_in_the_form() -> Outcome {
    let mut editor = Editor::new()?;
    editor.add();
    editor.command(F::SaveAs);
    editor.settle();
    for name in ["CON", "nul.fwdoc", "Com3.backup", "LPT9", "trailing."] {
        editor.act(Action::Name(String::from(name)));
        editor.act(Action::Submit);
        assert!(
            matches!(editor.studio.files.dialog, Some(Dialog::Browse(_))),
            "{name}"
        );
        assert!(editor.studio.files.pending.is_empty(), "{name}");
    }
    assert!(!editor.bound());
    Ok(())
}

/// Coming back to the window says which open files another program touched.
#[test]
fn a_file_changed_outside_is_said_when_the_window_comes_back() -> Outcome {
    let mut editor = Editor::new()?;
    editor.save_as("Shared");
    editor.settle();
    let file = editor.scratch.file("Shared.fwdoc");
    let saved = fs::read_to_string(&file)?;
    let back = |editor: &mut Editor| {
        editor.send(Message::ReadModules);
        editor.settle();
        editor.studio.footer_status().to_owned()
    };
    assert!(!back(&mut editor).contains("Shared"));

    let external = saved.replace("take_damage", "take_harm");
    fs::write(&file, &external)?;
    assert_eq!(
        back(&mut editor),
        "Shared changed on disk · File > Merge External Changes, or save to be asked"
    );
    assert_eq!(fs::read_to_string(&file)?, external);
    assert!(!editor.dirty());

    fs::write(&file, &saved)?;
    assert_eq!(back(&mut editor), "");

    fs::remove_file(&file)?;
    assert_eq!(
        back(&mut editor),
        "Shared is gone from disk · save to be asked"
    );
    assert!(!file.exists());
    editor.add();
    editor.command(F::Save);
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Conflict { .. })));
    assert!(!file.exists());
    Ok(())
}
