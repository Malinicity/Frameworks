//! Set as Startup Document: from the menu and after a save, with what each
//! refusal leaves on disk.

use super::hub::{SETTINGS, allow, at_home, bare_game, document, folder, game, hub, screen};
use super::*;
use crate::studio::files::startup::answer;
use crate::studio::welcome::{Decision, Msg, Request, Screen, Shown, Step};
use std::path::{Path, PathBuf};

const ENTRY: &[u8] = b"frameworks-project 1\nentry graphs/main.fwdoc\n";

/// The editor with the project at `root` entered and trusted.
fn entered(mut editor: Editor, root: &Path) -> Editor {
    hub(
        &mut editor,
        Msg::Ask(Request::OpenFolder(root.to_path_buf())),
    );
    editor.settle();
    allow(&mut editor);
    editor
}

fn named(editor: &mut Editor, name: &str) {
    editor.settle();
    editor.act(Action::Name(name.to_owned()));
    editor.act(Action::Submit);
}

fn proposed(editor: &Editor) -> Option<(Option<PathBuf>, PathBuf)> {
    match editor.dialog() {
        Some(Dialog::Startup(order)) => Some((
            order.previous().map(Path::to_path_buf),
            order.entry().to_path_buf(),
        )),
        _ => None,
    }
}

#[test]
fn save_as_offers_the_new_document_and_cancel_writes_nothing() -> Outcome {
    let scratch = Scratch::new()?;
    let root = game(&scratch, "Quest")?;
    let manifest = root.join("Game.fwks");
    let original = fs::read(root.join("graphs/main.fwdoc"))?;
    let mut editor = entered(at_home(scratch)?, &root);

    editor.command(F::SaveAs);
    named(&mut editor, "other");
    assert_eq!(
        proposed(&editor),
        None,
        "nothing before the save is confirmed"
    );
    editor.settle();
    let (previous, entry) = proposed(&editor).ok_or(Failure("no offer"))?;
    assert_eq!(
        previous.as_deref(),
        Some(Path::new("graphs").join("main.fwdoc").as_path())
    );
    // Save As starts beside the document.
    assert_eq!(entry, Path::new("graphs").join("other.fwdoc"));
    editor.act(Action::Cancel);
    editor.settle();
    assert_eq!(fs::read(&manifest)?, ENTRY);

    // An ordinary save of it asks nothing and writes no project file.
    editor.add();
    editor.command(F::Save);
    editor.settle();
    assert!(editor.dialog().is_none());
    assert_eq!(fs::read(&manifest)?, ENTRY);

    // The menu asks the same, and only the project file changes.
    let saved = fs::read(root.join("graphs/other.fwdoc"))?;
    editor.command(F::StartupDocument);
    editor.settle();
    assert!(proposed(&editor).is_some());
    editor.act(Action::Confirm);
    editor.settle();
    assert_eq!(
        fs::read_to_string(&manifest)?,
        "frameworks-project 1\nentry graphs/other.fwdoc\n"
    );
    assert_eq!(fs::read(root.join("graphs/other.fwdoc"))?, saved);
    assert_eq!(fs::read(root.join("graphs/main.fwdoc"))?, original);

    // It is already the one.
    editor.command(F::StartupDocument);
    editor.settle();
    assert!(editor.dialog().is_none());
    assert_eq!(editor.studio.status, "That is already the startup document");
    Ok(())
}

#[test]
fn unsaved_work_and_a_changed_project_file_are_not_written_over() -> Outcome {
    let scratch = Scratch::new()?;
    let text = document(9)?;
    let root = folder(
        &scratch,
        "Quest",
        &[
            (
                "Game.fwks",
                "frameworks-project 1\nentry graphs/main.fwdoc\n",
            ),
            ("project.godot", SETTINGS),
            ("graphs/main.fwdoc", &document(7)?),
            ("other.fwdoc", &text),
        ],
    )?;
    let manifest = root.join("Game.fwks");
    let mut editor = entered(at_home(scratch)?, &root);
    editor.open("other.fwdoc");
    editor.add();
    editor.command(F::StartupDocument);
    editor.settle();
    assert!(editor.dialog().is_none());
    editor.command(F::Save);
    editor.settle();
    editor.command(F::StartupDocument);
    editor.settle();
    assert!(proposed(&editor).is_some());

    let external = "frameworks-project 1\nentry else.fwdoc\n";
    fs::write(&manifest, external)?;
    editor.act(Action::Confirm);
    editor.settle();
    assert_eq!(fs::read_to_string(&manifest)?, external);
    assert!(matches!(
        editor.dialog(),
        Some(Dialog::Notice { path, .. }) if path.contains("else.fwdoc")
    ));
    Ok(())
}

#[test]
fn the_first_graph_is_announced_and_then_offered() -> Outcome {
    let scratch = Scratch::new()?;
    let root = bare_game(&scratch, "Quest")?;
    let manifest = root.join("Game.fwks");
    let mut editor = entered(at_home(scratch)?, &root);
    editor.command(F::New);
    editor.command(F::Save);
    let said = |editor: &Editor| {
        matches!(
            editor.dialog(),
            Some(Dialog::Browse(browser)) if browser.first_graph()
        )
    };
    assert!(said(&editor));
    // A place outside the project proposes nothing.
    let go = |editor: &mut Editor, folder: &Path| {
        editor.settle();
        editor.act(Action::Location(folder.display().to_string()));
        editor.act(Action::Go);
        editor.settle();
    };
    let outside = editor.scratch.path().to_path_buf();
    go(&mut editor, &outside);
    assert!(!said(&editor));
    go(&mut editor, &root);
    assert!(said(&editor));
    named(&mut editor, "main");
    editor.settle();
    assert_eq!(proposed(&editor), Some((None, PathBuf::from("main.fwdoc"))));
    editor.act(Action::Cancel);
    editor.settle();
    assert!(editor.studio.status.starts_with("Repair pending"));
    assert_eq!(fs::read_to_string(&manifest)?, "frameworks-project 1\n");
    assert!(root.join("main.fwdoc").is_file());

    editor.command(F::StartupDocument);
    editor.settle();
    editor.act(Action::Confirm);
    editor.settle();
    assert_eq!(
        fs::read_to_string(&manifest)?,
        "frameworks-project 1\nentry main.fwdoc\n"
    );
    Ok(())
}

#[test]
fn a_save_that_goes_on_to_close_asks_nothing_and_the_repair_stays_on_disk() -> Outcome {
    let scratch = Scratch::new()?;
    let root = bare_game(&scratch, "Quest")?;
    let mut editor = entered(at_home(scratch)?, &root);
    editor.command(F::New);
    editor.add();
    editor.command(F::Close);
    editor.act(Action::Confirm);
    named(&mut editor, "main");
    editor.settle();
    assert!(editor.dialog().is_none());
    assert!(root.join("main.fwdoc").is_file());
    assert_eq!(
        fs::read_to_string(root.join("Game.fwks"))?,
        "frameworks-project 1\n"
    );
    hub(&mut editor, Msg::Ask(Request::OpenFolder(root.clone())));
    editor.settle();
    assert_eq!(screen(&editor), Screen::Welcome(Step::Repair));
    assert!(matches!(
        editor.studio.hub.shown(),
        Shown::Decided(decision) if matches!(**decision, Decision::Repair(..))
    ));
    Ok(())
}

#[test]
fn a_write_that_cannot_be_told_apart_from_a_done_one_claims_nothing() -> Outcome {
    let scratch = Scratch::new()?;
    let root = game(&scratch, "Quest")?;
    let manifest = root.join("Game.fwks");
    let mut editor = entered(at_home(scratch)?, &root);
    editor.command(F::SaveAs);
    named(&mut editor, "other");
    editor.settle();
    let order = match editor.dialog() {
        Some(Dialog::Startup(order)) => (**order).clone(),
        _ => return Err(Box::new(Failure("no offer"))),
    };
    let unsure = "What was written is not known · check the project file";

    // The worker dies: it may or may not have replaced the file.
    editor.act(Action::Confirm);
    editor.lose();
    assert_eq!(editor.studio.status, unsure);
    editor.act(Action::Cancel);

    // An error over a file that still holds what it did is a refusal.
    let failed = || Err(String::from("not read back"));
    editor.act(Action::Startup(answer(&order, failed())));
    assert_eq!(editor.studio.status, "The startup document was not changed");
    editor.act(Action::Cancel);

    // The same error over a file that names the new document is not.
    fs::write(
        &manifest,
        "frameworks-project 1\nentry graphs/other.fwdoc\n",
    )?;
    editor.act(Action::Startup(answer(&order, failed())));
    assert_eq!(editor.studio.status, unsure);
    Ok(())
}
