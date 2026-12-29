use super::reference::Msg;
use super::{Command, Message, bindings};
use crate::graph::Direction;
use iced::{Event, event, keyboard, window};
use keyboard::key::Named;

pub(super) const SEARCH_ID: &str = "frameworks-symbol-search";
pub(super) const PALETTE_ID: &str = "frameworks-node-search";
pub(super) const OFFER_ID: &str = "frameworks-offer-search";
pub(super) const NAME_ID: &str = "frameworks-node-name";
pub(super) const GIVEN_ID: &str = "frameworks-given-value";
/// What an open dialog is laid in, which is as far as Tab goes while it is up.
pub(super) const MODAL_ID: &str = "frameworks-modal";

/// The command a key press asks for, with the keys as they are assigned now.
pub fn shortcut(event: &keyboard::Event) -> Option<Command> {
    bindings::with_active(|map| map.command(event))
}

/// Whether a command acts on what the canvas holds, and so waits for the
/// canvas to have the keyboard. Every other one works from anywhere.
const fn of_the_canvas(command: Command) -> bool {
    matches!(
        command,
        Command::Copy
            | Command::Cut
            | Command::Paste(_)
            | Command::Duplicate
            | Command::Delete
            | Command::DisconnectSelected
            | Command::SelectAll
            | Command::SelectLinked(_)
            | Command::Nudge(_)
            | Command::Arrange(_)
            | Command::Reroute { .. }
            | Command::AddFrame
            | Command::Find
            | Command::SearchPalette
            | Command::Rename
            | Command::CycleTab(_)
            | Command::CycleNode { .. }
            | Command::CloseTab
            | Command::Camera(_)
            | Command::ToggleEnabled
            | Command::ToggleBreakpoint
    )
}

pub(super) fn unhandled(
    event: Event,
    status: event::Status,
    _window: window::Id,
) -> Option<Message> {
    if let Event::Window(window::Event::FileDropped(path)) = event {
        return Some(Message::Assets(super::assets::Msg::Dropped(path)));
    }
    if matches!(event, Event::Window(window::Event::Unfocused)) {
        return Some(Message::DismissPopup);
    }
    if matches!(event, Event::Window(window::Event::Focused)) {
        return Some(Message::ReadModules);
    }
    if status != event::Status::Ignored {
        // A field gives up the keyboard, and the menu it is in goes with it.
        let escape = matches!(
            event,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(Named::Escape),
                repeat: false,
                ..
            })
        );
        return escape.then_some(Message::Reference(Msg::Leave));
    }
    if let Event::Keyboard(key_event) = &event
        && let Some(command) = shortcut(key_event)
    {
        if !of_the_canvas(command) {
            return Some(match command {
                Command::Undo | Command::Redo => Message::Outside(command),
                _ => Message::Shortcut(command),
            });
        }
        // The canvas takes these keys while it has the keyboard, and so does a
        // field. Elsewhere they are for what the Explorer picked.
        let picked = match command {
            Command::Delete => Some(super::declare::Act::DeletePicked),
            Command::Rename => Some(super::declare::Act::RenamePicked),
            _ => None,
        };
        if let Some(act) = picked {
            return Some(Message::Declare(act));
        }
    }
    match event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(Named::Tab),
            modifiers,
            repeat: false,
            ..
        }) if !modifiers.command() && !modifiers.alt() => {
            Some(Message::FocusStep(modifiers.shift()))
        }
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(Named::Escape),
            repeat: false,
            ..
        }) => Some(Message::Escape),
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(Named::Enter),
            modifiers,
            repeat: false,
            ..
        }) if modifiers.is_empty() => Some(Message::File(super::files::Action::Default)),
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key),
            modifiers,
            ..
        }) if modifiers.is_empty() => menu_key(key).map(Message::MenuKey),
        _ => None,
    }
}

const fn menu_key(key: Named) -> Option<super::MenuKey> {
    use super::MenuKey;
    match key {
        Named::ArrowLeft => Some(MenuKey::Move(Direction::Left)),
        Named::ArrowRight => Some(MenuKey::Move(Direction::Right)),
        Named::ArrowUp => Some(MenuKey::Move(Direction::Up)),
        Named::ArrowDown => Some(MenuKey::Move(Direction::Down)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::declare::{Act, NewSymbol};
    use keyboard::key::{Code, Physical};
    use keyboard::{Key, Location, Modifiers};

    #[test]
    fn declaration_shortcuts_work_while_the_canvas_is_not_focused() {
        let outside = |key: &str, code, modifiers| {
            let event = press(
                Key::Character(key.into()),
                Physical::Code(code),
                modifiers,
                false,
            );
            unhandled(
                Event::Keyboard(event),
                event::Status::Ignored,
                window::Id::unique(),
            )
        };
        let chord = Modifiers::COMMAND | Modifiers::SHIFT;
        assert!(matches!(
            outside("e", Code::KeyE, chord),
            Some(Message::Shortcut(Command::Declare(NewSymbol::Member)))
        ));
        assert!(matches!(
            outside("u", Code::KeyU, chord),
            Some(Message::Shortcut(Command::Declare(NewSymbol::Function)))
        ));
        assert!(matches!(
            outside("z", Code::KeyZ, Modifiers::COMMAND),
            Some(Message::Outside(Command::Undo))
        ));
        let definition = press(
            Key::Named(Named::F12),
            Physical::Code(Code::F12),
            Modifiers::NONE,
            false,
        );
        let definition = unhandled(
            Event::Keyboard(definition),
            event::Status::Ignored,
            window::Id::unique(),
        );
        assert!(matches!(
            definition,
            Some(Message::Shortcut(Command::Definition))
        ));
    }

    #[test]
    fn delete_and_rename_reach_the_picked_declaration_while_the_canvas_is_not_focused() {
        let outside = |named, code| {
            let event = press(
                Key::Named(named),
                Physical::Code(code),
                Modifiers::NONE,
                false,
            );
            unhandled(
                Event::Keyboard(event),
                event::Status::Ignored,
                window::Id::unique(),
            )
        };
        assert!(matches!(
            outside(Named::Delete, Code::Delete),
            Some(Message::Declare(Act::DeletePicked))
        ));
        assert!(matches!(
            outside(Named::F2, Code::F2),
            Some(Message::Declare(Act::RenamePicked))
        ));
    }

    fn press(
        key: Key,
        physical_key: Physical,
        modifiers: Modifiers,
        repeat: bool,
    ) -> keyboard::Event {
        keyboard::Event::KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key,
            location: Location::Standard,
            modifiers,
            text: None,
            repeat,
        }
    }

    #[test]
    fn shortcuts_respect_modifiers_and_repeat() {
        let z = |modifiers, repeat| {
            press(
                Key::Character("z".into()),
                Physical::Code(Code::KeyZ),
                modifiers,
                repeat,
            )
        };
        assert!(matches!(
            shortcut(&z(Modifiers::COMMAND, false)),
            Some(Command::Undo)
        ));
        assert!(matches!(
            shortcut(&z(Modifiers::COMMAND | Modifiers::SHIFT, false)),
            Some(Command::Redo)
        ));
        assert!(shortcut(&z(Modifiers::COMMAND, true)).is_none());
        assert!(shortcut(&z(Modifiers::COMMAND | Modifiers::ALT, false)).is_none());
        let arrow = press(
            Key::Named(Named::ArrowLeft),
            Physical::Code(Code::ArrowLeft),
            Modifiers::NONE,
            true,
        );
        assert!(matches!(
            shortcut(&arrow),
            Some(Command::Nudge(Direction::Left))
        ));
    }
}
