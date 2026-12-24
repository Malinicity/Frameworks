use super::declare::NewSymbol;
use super::files::{FileCommand, GraphCommand};
use super::navigate::Go;
use super::reference::Msg;
use super::{Command, Message};
use crate::graph::{CameraAction, Direction};
use iced::{Event, event, keyboard, window};
use keyboard::key::Named;

pub(super) const SEARCH_ID: &str = "frameworks-symbol-search";
pub(super) const PALETTE_ID: &str = "frameworks-node-search";
pub(super) const OFFER_ID: &str = "frameworks-offer-search";
pub(super) const NAME_ID: &str = "frameworks-node-name";
pub(super) const GIVEN_ID: &str = "frameworks-given-value";
/// What an open dialog is laid in, which is as far as Tab goes while it is up.
pub(super) const MODAL_ID: &str = "frameworks-modal";

pub fn shortcut(event: &keyboard::Event) -> Option<Command> {
    let keyboard::Event::KeyPressed {
        key,
        modified_key,
        physical_key,
        modifiers,
        repeat,
        ..
    } = event
    else {
        return None;
    };
    if modifiers.alt() {
        let travel = match key.as_ref() {
            keyboard::Key::Named(Named::ArrowLeft) => Some(Go::Back),
            keyboard::Key::Named(Named::ArrowRight) => Some(Go::Forward),
            _ => None,
        };
        if let Some(go) = travel.filter(|_| !modifiers.command() && !modifiers.shift()) {
            return (!*repeat).then_some(Command::Go(go));
        }
        let save_as = modifiers.command()
            && !modifiers.shift()
            && !*repeat
            && key
                .to_latin(*physical_key)
                .map(|value| value.to_ascii_lowercase())
                == Some('s');
        return save_as.then_some(Command::File(FileCommand::SaveAs));
    }
    if modifiers.logo() && !modifiers.command() {
        return None;
    }
    if modifiers.command() {
        if *repeat {
            return None;
        }
        if modifiers.shift() && *key == keyboard::Key::Named(Named::Delete) {
            return Some(Command::Graph(GraphCommand::Delete(None)));
        }
        match key.as_ref() {
            keyboard::Key::Named(Named::PageDown) => return Some(Command::CycleGraph(false)),
            keyboard::Key::Named(Named::PageUp) => return Some(Command::CycleGraph(true)),
            _ => {}
        }
        if *key == keyboard::Key::Named(Named::Tab) {
            return Some(Command::CycleTab(modifiers.shift()));
        }
        let character = key
            .to_latin(*physical_key)
            .map(|value| value.to_ascii_lowercase());
        return match character {
            Some('z') if modifiers.shift() => Some(Command::Redo),
            Some('z') => Some(Command::Undo),
            Some('y') => Some(Command::Redo),
            Some('c') => Some(Command::Copy),
            Some('x') => Some(Command::Cut),
            Some('e') if modifiers.shift() => Some(Command::Declare(NewSymbol::Member)),
            Some('v') => Some(Command::Paste(None)),
            Some('d') if modifiers.shift() => Some(Command::Graph(GraphCommand::Duplicate(None))),
            Some('d') => Some(Command::Duplicate),
            Some('r') if modifiers.shift() => Some(Command::Graph(GraphCommand::Rename(None))),
            Some('a') => Some(Command::SelectAll),
            Some('f') if modifiers.shift() => Some(Command::Go(Go::FindAll)),
            Some('u') if modifiers.shift() => Some(Command::Declare(NewSymbol::Function)),
            Some('f' | 'k') => Some(Command::Find),
            Some('w') => Some(Command::CloseTab),
            Some('b') => Some(Command::Compile),
            Some('l') => Some(Command::ConnectPins),
            // Not F10: Windows answers it with a modal loop for its own menu.
            Some('m') => Some(Command::MenuBar),
            Some('n') if modifiers.shift() => Some(Command::Graph(GraphCommand::New)),
            Some('n') => Some(Command::File(FileCommand::New)),
            Some('o') => Some(Command::File(FileCommand::Open)),
            Some(',') => Some(Command::File(FileCommand::Preferences)),
            Some('s') if modifiers.shift() => Some(Command::File(FileCommand::SaveAll)),
            Some('s') => Some(Command::File(FileCommand::Save)),
            Some('p') if modifiers.shift() => Some(Command::SearchPalette),
            Some('0') => Some(Command::Camera(CameraAction::Reset)),
            Some('+' | '=') => Some(Command::Camera(CameraAction::ZoomIn)),
            Some('-') => Some(Command::Camera(CameraAction::ZoomOut)),
            _ => match modified_key.as_ref() {
                keyboard::Key::Character("+") => Some(Command::Camera(CameraAction::ZoomIn)),
                _ => None,
            },
        };
    }
    let direction = match key.as_ref() {
        keyboard::Key::Named(Named::ArrowLeft) => Some(Direction::Left),
        keyboard::Key::Named(Named::ArrowRight) => Some(Direction::Right),
        keyboard::Key::Named(Named::ArrowUp) => Some(Direction::Up),
        keyboard::Key::Named(Named::ArrowDown) => Some(Direction::Down),
        _ => None,
    };
    if let Some(direction) = direction {
        return Some(Command::Nudge(direction));
    }
    if *repeat {
        return None;
    }
    match key.as_ref() {
        keyboard::Key::Named(Named::Delete) => Some(Command::Delete),
        keyboard::Key::Named(Named::PageDown) => Some(Command::CycleNode {
            reverse: false,
            extend: modifiers.shift(),
        }),
        keyboard::Key::Named(Named::PageUp) => Some(Command::CycleNode {
            reverse: true,
            extend: modifiers.shift(),
        }),
        keyboard::Key::Named(Named::Space) => Some(Command::SearchPalette),
        keyboard::Key::Named(Named::Home) => Some(Command::Camera(CameraAction::FrameAll)),
        keyboard::Key::Named(Named::F1) => Some(Command::Aid(super::help::Aid::Node)),
        keyboard::Key::Named(Named::F2) => Some(Command::Rename),
        keyboard::Key::Named(Named::F5) if modifiers.shift() => Some(Command::StopRun),
        keyboard::Key::Named(Named::F5) => Some(Command::Run),
        keyboard::Key::Named(Named::F6) => Some(Command::PauseRun),
        keyboard::Key::Named(Named::F7) => Some(Command::Validate),
        keyboard::Key::Named(Named::F8) => Some(Command::StepOver),
        keyboard::Key::Named(Named::F11) if modifiers.shift() => Some(Command::StepOut),
        keyboard::Key::Named(Named::F11) => Some(Command::StepInto),
        keyboard::Key::Named(Named::F9) => Some(Command::ToggleBreakpoint),
        keyboard::Key::Named(Named::F12) if !modifiers.shift() => Some(Command::Definition),
        keyboard::Key::Named(Named::F12) if modifiers.shift() => {
            Some(Command::Dock(super::DockTab::References))
        }
        _ => match key
            .to_latin(*physical_key)
            .map(|value| value.to_ascii_lowercase())
        {
            Some('f') => Some(Command::Camera(CameraAction::FrameSelection)),
            Some('c') => Some(Command::AddFrame),
            Some('q') => Some(Command::Arrange(crate::graph::Arrangement::Straighten)),
            _ => None,
        },
    }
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
        && let Some(
            command @ (Command::File(_)
            | Command::Graph(_)
            | Command::CycleGraph(_)
            | Command::ConnectPins
            | Command::Declare(_)
            | Command::Go(_)
            | Command::Definition
            | Command::Compile
            | Command::Undo
            | Command::Redo
            | Command::Aid(_)
            | Command::Run
            | Command::StopRun
            | Command::PauseRun
            | Command::StepOver
            | Command::StepInto
            | Command::StepOut
            | Command::Validate
            | Command::Dock(_)
            | Command::MenuBar),
        ) = shortcut(key_event)
    {
        return Some(match command {
            Command::Undo | Command::Redo => Message::Outside(command),
            _ => Message::Shortcut(command),
        });
    }
    // The canvas takes this key while it has the keyboard, and so does a field.
    if let Event::Keyboard(key_event) = &event
        && matches!(shortcut(key_event), Some(Command::Delete))
    {
        return Some(Message::Declare(super::declare::Act::DeletePicked));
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
