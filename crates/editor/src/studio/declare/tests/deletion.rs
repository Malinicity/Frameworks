//! `Delete` on a declaration picked in the Explorer.

use super::{Outcome, act, selected, send, studio};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::keys::unhandled;
use crate::studio::{Command, Message, Studio};
use iced::keyboard::key::{Code, Named, Physical};
use iced::keyboard::{self, Key, Location, Modifiers};
use iced::{Event, event, window};
use visual::graph::SymbolId;

fn declared(studio: &Studio, id: SymbolId) -> bool {
    let document = studio.workspace.document();
    document.is_some_and(|d| d.authoring().symbols().variable(id).is_some())
}

#[test]
fn delete_removes_the_declaration_picked_in_the_explorer() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Member));
    let id = selected(&studio)?;
    // Creating it does not give it the key, nor does a press on the canvas
    // after it was picked.
    send(&mut studio, Message::Shortcut(Command::Delete));
    assert!(declared(&studio, id));
    act(&mut studio, Act::Select(id));
    send(&mut studio, Message::FocusCanvas);
    send(&mut studio, Message::Shortcut(Command::Delete));
    assert!(declared(&studio, id));
    act(&mut studio, Act::Select(id));
    send(&mut studio, Message::Shortcut(Command::Delete));
    assert!(!declared(&studio, id));
    Ok(())
}

/// A pick in the Explorer leaves the canvas without the keyboard, so the key arrives here.
#[test]
fn the_key_that_no_widget_took_deletes_what_was_picked() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Member));
    let id = selected(&studio)?;
    let key = Key::Named(Named::Delete);
    let press = Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: Physical::Code(Code::Delete),
        location: Location::Standard,
        modifiers: Modifiers::default(),
        text: None,
        repeat: false,
    });
    let heard = |status| unhandled(press.clone(), status, window::Id::unique());
    assert!(heard(event::Status::Captured).is_none());
    let message = heard(event::Status::Ignored);
    assert!(message.is_some());
    act(&mut studio, Act::Select(id));
    if let Some(message) = message {
        send(&mut studio, message);
    }
    assert!(!declared(&studio, id));
    Ok(())
}
