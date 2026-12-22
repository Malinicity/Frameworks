//! The keyboard of the hub: what Escape goes back from and what the chords of
//! New and Open ask for.

use crate::studio::files::{Dialog, FileCommand, Purpose};
use crate::studio::welcome::{Screen, Step};
use crate::studio::{Command, Message, Studio};
use visual::graph::GraphError;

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
