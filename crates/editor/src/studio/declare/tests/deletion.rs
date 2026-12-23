//! `Delete` on a declaration picked in the Explorer.

use super::{Outcome, act, selected, send, studio};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{Command, Message};

#[test]
fn delete_removes_the_declaration_picked_in_the_explorer() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Member));
    let id = selected(&studio)?;
    let declared = |studio: &crate::studio::Studio| {
        let document = studio.workspace.document();
        document.is_some_and(|d| d.authoring().symbols().variable(id).is_some())
    };
    // Creating it does not give it the key, nor does a press on the canvas
    // after it was picked.
    send(&mut studio, Message::Shortcut(Command::Delete));
    assert!(declared(&studio));
    act(&mut studio, Act::Select(id));
    send(&mut studio, Message::FocusCanvas);
    send(&mut studio, Message::Shortcut(Command::Delete));
    assert!(declared(&studio));
    act(&mut studio, Act::Select(id));
    send(&mut studio, Message::Shortcut(Command::Delete));
    assert!(!declared(&studio));
    Ok(())
}
