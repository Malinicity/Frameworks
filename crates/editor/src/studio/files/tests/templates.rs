//! A selection kept as a template, and put back in another document.

use super::{Editor, F, Outcome};
use crate::studio::files::{Action, Dialog};
use visual::graph::Kind;

fn kinds(editor: &Editor) -> Vec<Kind> {
    let nodes = editor.studio.session().graph().nodes();
    nodes.map(|node| node.kind()).collect()
}

fn choose(editor: &mut Editor, command: F, name: &str) {
    editor.command(command);
    editor.settle();
    editor.act(Action::Name(name.to_owned()));
    editor.act(Action::Submit);
    editor.settle();
}

#[test]
fn a_selection_saved_as_a_template_comes_back_in_another_document() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.add();
    editor.add();
    let ids = node_ids(&editor);
    editor
        .studio
        .select_nodes(&ids, crate::studio::Combine::Replace);
    choose(&mut editor, F::SaveTemplate, "Two checks");
    assert!(
        editor.studio.files.dialog.is_none(),
        "{}",
        editor.studio.status
    );
    assert!(
        editor
            .scratch
            .file("templates")
            .join("Two checks.fwdoc")
            .is_file()
    );

    // The same name is not written over without being asked for again.
    choose(&mut editor, F::SaveTemplate, "Two checks");
    assert!(matches!(
        editor.studio.files.dialog,
        Some(Dialog::Browse(_))
    ));
    editor.act(Action::Cancel);

    editor.command(F::New);
    let before = kinds(&editor);
    assert!(before.is_empty());
    choose(&mut editor, F::InsertTemplate, "Two checks.fwdoc");
    assert_eq!(
        kinds(&editor),
        [Kind::Health, Kind::Health],
        "{}",
        editor.studio.status
    );
    assert_eq!(editor.studio.selection.len(), 2);
    Ok(())
}

#[test]
fn a_template_holds_nothing_that_only_its_document_declares() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    let act = crate::studio::declare::Act::Create(crate::studio::declare::NewSymbol::Member);
    editor.send(crate::studio::Message::Declare(act));
    let variable = editor
        .studio
        .declarations
        .selected()
        .ok_or(super::Failure("no variable"))?;
    editor.send(crate::studio::Message::Add(Kind::Get(variable)));
    choose(&mut editor, F::SaveTemplate, "Mine");
    assert!(!editor.scratch.file("templates").join("Mine.fwdoc").exists());
    assert_eq!(
        editor.studio.status,
        "A template holds only what the language and the engine declare"
    );
    Ok(())
}

#[test]
fn a_template_is_saved_when_the_state_folder_is_named_as_the_system_names_it() -> Outcome {
    let mut editor = Editor::new()?;
    // What the environment gives: the folder without the resolved prefix.
    let folder = editor.studio.files.drafts.folder.take().ok_or("no state")?;
    let plain = crate::storage::display(&folder);
    editor.studio.files.drafts.folder = Some(plain.into());
    editor.command(F::New);
    editor.add();
    let ids = node_ids(&editor);
    editor
        .studio
        .select_nodes(&ids, crate::studio::Combine::Replace);
    choose(&mut editor, F::SaveTemplate, "One check");
    assert!(
        editor.studio.files.dialog.is_none(),
        "{}",
        editor.studio.status
    );
    Ok(())
}

fn node_ids(editor: &Editor) -> Vec<visual::graph::NodeId> {
    let nodes = editor.studio.session().graph().nodes();
    nodes.map(|node| node.id()).collect()
}
