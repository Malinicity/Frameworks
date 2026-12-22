//! The keyboard of the hub: what Escape goes back from and what the chords of
//! New and Open ask for.

use crate::storage::tests::Scratch;
use crate::studio::files::{Action, Dialog, FileCommand, Purpose};
use crate::studio::welcome::{Msg, Request, Screen, Step};
use crate::studio::{Command, Message, Studio};
use std::error::Error;
use visual::graph::{GraphError, Kind};

const HOME: Screen = Screen::Welcome(Step::Home);

fn at_home() -> Result<Studio, GraphError> {
    let mut studio = Studio::new()?;
    drop(studio.start_from(crate::studio::app::Sources {
        preferences: None,
        folder: None,
        drafts: None,
        projects: None,
        named: None,
        asked: None,
    }));
    Ok(studio)
}

fn send(studio: &mut Studio, message: Message) {
    drop(studio.update(message));
}

#[test]
fn escape_closes_the_dialog_first_then_goes_back_and_stays_at_home() -> Result<(), GraphError> {
    let mut studio = at_home()?;
    send(&mut studio, Message::Escape);
    assert_eq!(studio.hub.screen(), HOME);

    let new = Message::Shortcut(Command::File(FileCommand::New));
    send(&mut studio, new);
    assert_eq!(studio.hub.screen(), Screen::Welcome(Step::New));
    send(&mut studio, Message::Escape);
    assert_eq!(studio.hub.screen(), HOME);

    send(
        &mut studio,
        Message::Shortcut(Command::File(FileCommand::Open)),
    );
    let chooser = match &studio.files.dialog {
        Some(Dialog::Browse(browser)) => Some(browser.purpose()),
        _ => None,
    };
    assert_eq!(chooser, Some(Purpose::Manifest));
    send(&mut studio, Message::Escape);
    assert!(studio.files.dialog.is_none());
    assert_eq!(studio.hub.screen(), HOME);
    Ok(())
}

#[test]
fn escape_and_window_close_are_taken_while_a_folder_is_looked_at() -> Result<(), Box<dyn Error>> {
    let folder = Scratch::new()?;
    let ask = || {
        let asked = Request::OpenFolder(folder.path().to_path_buf());
        Message::File(Action::Hub(Msg::Ask(asked)))
    };
    let inspecting = Screen::Welcome(Step::Inspecting);
    let mut studio = at_home().map_err(GraphError::message)?;
    send(&mut studio, ask());
    assert_eq!(studio.hub.screen(), inspecting);
    send(&mut studio, Message::Escape);
    studio.deliver();
    assert_eq!(studio.hub.screen(), HOME);
    assert!(!studio.hub.busy() && studio.project_path().is_none());

    // Something unsaved, so that closing the window has to ask.
    send(&mut studio, Message::File(Action::Hub(Msg::Resume)));
    send(&mut studio, Message::Add(Kind::Health));
    send(&mut studio, Message::File(Action::Hub(Msg::Home)));
    send(&mut studio, ask());
    let close = Action::Command(FileCommand::Exit);
    send(&mut studio, Message::File(close));
    assert!(matches!(studio.files.dialog, Some(Dialog::Unsaved { .. })));
    // The decision on top takes Escape, and the hub keeps its place.
    let shown = studio.hub.screen();
    send(&mut studio, Message::Escape);
    assert!(studio.files.dialog.is_none());
    assert_eq!(studio.hub.screen(), shown);
    studio.deliver();
    assert!(studio.project_path().is_none());
    let document = studio.workspace.document();
    assert!(document.is_some_and(|document| document.is_dirty()));
    Ok(())
}
