//! The dialogues of a document written as Rust, through the file chooser.

use super::*;
use crate::studio::contents::{Msg, RowMsg, TalkMsg};
use crate::studio::declare::{Act, NewSymbol};

fn write(editor: &mut Editor, name: &str) {
    editor.command(F::WriteContent);
    editor.settle();
    editor.act(Action::Name(String::from(name)));
    editor.act(Action::Submit);
    editor.settle();
}

fn dialogue(editor: &mut Editor) {
    editor.send(Message::Declare(Act::Create(NewSymbol::Dialogue)));
    editor.send(Message::Content(Msg::Talk(TalkMsg::Add("say"))));
}

#[test]
fn the_dialogues_of_a_document_are_written_as_rust_and_only_over_what_the_compiler_wrote() -> Outcome
{
    let mut editor = Editor::new()?;
    editor.command(F::New);
    dialogue(&mut editor);
    write(&mut editor, "talks");
    let path = editor.scratch.file("talks.rs");
    let text = fs::read_to_string(&path)?;
    assert!(text.starts_with(compiler::WRITTEN), "{text}");
    assert!(text.contains("impl Library for Dialogues"), "{text}");

    // Writing again replaces what is its own.
    editor.send(Message::Content(Msg::Talk(TalkMsg::Add("say"))));
    write(&mut editor, "talks");
    assert_ne!(fs::read_to_string(&path)?, text);

    // A file of someone else is left as it is.
    let theirs = editor.scratch.file("theirs.rs");
    fs::write(&theirs, "fn main() {}\n")?;
    write(&mut editor, "theirs");
    assert_eq!(fs::read_to_string(&theirs)?, "fn main() {}\n");
    assert_eq!(
        editor.studio.status,
        "That file is not one the compiler wrote, so it was not replaced"
    );
    Ok(())
}

#[test]
fn a_document_without_dialogues_writes_nothing() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    write(&mut editor, "none");
    assert!(!editor.scratch.file("none.rs").exists());
    assert_eq!(editor.studio.status, "The document has nothing to write");
    Ok(())
}

#[test]
fn the_items_of_a_document_are_written_as_the_catalog_of_the_game() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.send(Message::Declare(Act::Create(NewSymbol::Items)));
    editor.send(Message::Content(Msg::Rows(RowMsg::Add)));
    write(&mut editor, "things");
    let text = fs::read_to_string(editor.scratch.file("things.rs"))?;
    assert!(text.starts_with(compiler::WRITTEN), "{text}");
    assert!(text.contains("pub fn catalog() -> Option<inventory_core::Catalog>"));
    assert!(text.contains("inventory_core::ItemProtoId(0)"));
    assert_eq!(editor.studio.status, "Game content written");
    Ok(())
}

#[test]
fn tables_of_quests_without_a_quest_write_nothing() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.send(Message::Declare(Act::Create(NewSymbol::Quests)));
    write(&mut editor, "tasks");
    // Tables with no quest in them have nothing the book could hold.
    assert_eq!(editor.studio.status, "The document has nothing to write");
    Ok(())
}
