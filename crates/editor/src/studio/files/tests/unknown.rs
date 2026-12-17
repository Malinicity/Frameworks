//! A file holding records this version does not know is user content: it is
//! refused whole, and nothing here rewrites it.

use super::*;

/// A saved document with a record from a later version added to it.
fn from_the_future() -> Result<(Editor, String), Box<dyn Error>> {
    let mut editor = Editor::new()?;
    editor.save_as("Later");
    editor.settle();
    let path = editor.scratch.file("Later.fwdoc");
    let mut text = fs::read_to_string(&path)?;
    let at = text.find('\n').ok_or(Failure("no header"))? + 1;
    text.insert_str(at, "hologram 7 \"kept by a newer editor\"\n");
    fs::write(&path, &text)?;
    editor.command(F::Close);
    editor.settle();
    Ok((editor, text))
}

#[test]
fn opening_it_is_refused_at_the_record_and_changes_no_byte() -> Outcome {
    let (mut editor, text) = from_the_future()?;
    let open = editor.studio.workspace.documents().len();
    editor.open("Later.fwdoc");
    let Some(Dialog::Browse(browser)) = editor.dialog() else {
        return Err(Box::new(Failure("the chooser did not stay open")));
    };
    assert!(browser.error().is_some());
    assert_eq!(editor.studio.workspace.documents().len(), open);
    assert_eq!(
        fs::read_to_string(editor.scratch.file("Later.fwdoc"))?,
        text
    );
    Ok(())
}

#[test]
fn saving_another_document_under_its_name_asks_first() -> Outcome {
    let (mut editor, text) = from_the_future()?;
    editor.command(F::New);
    editor.settle();
    editor.add();
    editor.save_as("Later");
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Confirm { .. })));
    assert_eq!(
        fs::read_to_string(editor.scratch.file("Later.fwdoc"))?,
        text
    );
    Ok(())
}

#[test]
fn enter_does_not_answer_that_question() -> Outcome {
    let (mut editor, text) = from_the_future()?;
    editor.command(F::New);
    editor.settle();
    editor.add();
    editor.save_as("Later");
    editor.settle();
    editor.act(Action::Default);
    editor.settle();
    assert_eq!(
        fs::read_to_string(editor.scratch.file("Later.fwdoc"))?,
        text
    );
    Ok(())
}
