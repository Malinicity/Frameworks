//! The commands found by name, the list of keys and the way back to the
//! panels.

use super::shortcuts;
use crate::studio::files::{Action, Dialog, Files};
use crate::studio::help::Aid;
use crate::studio::menu::Command;
use crate::studio::{Message, Studio};
use visual::graph::GraphError;

fn studio() -> Result<Studio, GraphError> {
    let mut studio = Studio::new()?;
    studio.files = Files::new(None, None);
    Ok(studio)
}

fn labels(studio: &Studio, query: &str) -> Vec<&'static str> {
    let found = studio.commands(query);
    found.iter().map(|held| held.label).collect()
}

#[test]
fn a_command_is_found_by_name_and_run_and_one_that_cannot_be_done_is_not_offered()
-> Result<(), GraphError> {
    let mut studio = studio()?;
    studio.select(None);
    let offered = labels(&studio, "edit");
    assert!(
        offered.contains(&"Find…") && !offered.contains(&"Cut"),
        "{offered:?}"
    );
    assert_eq!(
        labels(&studio, "new document"),
        ["New Document", "New Sample Document"]
    );
    assert_eq!(labels(&studio, "disconnect selection"), Vec::<&str>::new());

    let open = Command::Aid(Aid::Commands).message(&studio);
    drop(studio.update(open.ok_or(GraphError::Unresolved)?));
    assert!(matches!(studio.files.dialog, Some(Dialog::Commands(_))));
    let typed = Action::Commands(String::from("new document"));
    drop(studio.update(Message::File(typed)));
    let before = studio.workspace.documents().len();
    drop(studio.update(Message::File(Action::Submit)));
    assert!(studio.files.dialog.is_none());
    assert_eq!(studio.workspace.documents().len(), before + 1);
    Ok(())
}

#[test]
fn the_keys_are_listed_and_the_panels_come_back() -> Result<(), GraphError> {
    let listed = shortcuts();
    assert!(listed.contains("Ctrl+Z  —  Edit · Undo\n"), "{listed}");
    let mut studio = studio()?;
    drop(studio.update(Message::Focus));
    assert!(!studio.explorer && !studio.inspector && !studio.diagnostics);
    let back = Command::ResetWorkspace.message(&studio);
    drop(studio.update(back.ok_or(GraphError::Unresolved)?));
    assert!(studio.explorer && studio.inspector && studio.diagnostics);
    Ok(())
}
