//! A box that takes the next key or mouse button as an input event. While it
//! is shown every key goes to it; the mouse only over the box, so that the
//! rest of the window can still be pressed.

use builder::{InputEvent, Modifiers, key_code};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::keyboard::key::{Code, Physical};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, keyboard};
use mouse::{Button, ScrollDelta};

pub(in crate::studio) struct Capture<'a, Message> {
    content: Element<'a, Message>,
    take: Box<dyn Fn(InputEvent) -> Message + 'a>,
}

#[derive(Default)]
struct State {
    modifiers: keyboard::Modifiers,
    /// A modifier key held with nothing else: released, it is the event.
    lone: Option<Code>,
}

impl<'a, Message> Capture<'a, Message> {
    pub(in crate::studio) fn new(
        content: impl Into<Element<'a, Message>>,
        take: impl Fn(InputEvent) -> Message + 'a,
    ) -> Self {
        Self {
            content: content.into(),
            take: Box::new(take),
        }
    }
}

/// The name the engine gives the key at this place of the keyboard.
const PLACES: &[(Code, &str)] = &[
    (Code::KeyA, "A"),
    (Code::KeyB, "B"),
    (Code::KeyC, "C"),
    (Code::KeyD, "D"),
    (Code::KeyE, "E"),
    (Code::KeyF, "F"),
    (Code::KeyG, "G"),
    (Code::KeyH, "H"),
    (Code::KeyI, "I"),
    (Code::KeyJ, "J"),
    (Code::KeyK, "K"),
    (Code::KeyL, "L"),
    (Code::KeyM, "M"),
    (Code::KeyN, "N"),
    (Code::KeyO, "O"),
    (Code::KeyP, "P"),
    (Code::KeyQ, "Q"),
    (Code::KeyR, "R"),
    (Code::KeyS, "S"),
    (Code::KeyT, "T"),
    (Code::KeyU, "U"),
    (Code::KeyV, "V"),
    (Code::KeyW, "W"),
    (Code::KeyX, "X"),
    (Code::KeyY, "Y"),
    (Code::KeyZ, "Z"),
    (Code::Digit0, "0"),
    (Code::Digit1, "1"),
    (Code::Digit2, "2"),
    (Code::Digit3, "3"),
    (Code::Digit4, "4"),
    (Code::Digit5, "5"),
    (Code::Digit6, "6"),
    (Code::Digit7, "7"),
    (Code::Digit8, "8"),
    (Code::Digit9, "9"),
    (Code::Numpad0, "Kp0"),
    (Code::Numpad1, "Kp1"),
    (Code::Numpad2, "Kp2"),
    (Code::Numpad3, "Kp3"),
    (Code::Numpad4, "Kp4"),
    (Code::Numpad5, "Kp5"),
    (Code::Numpad6, "Kp6"),
    (Code::Numpad7, "Kp7"),
    (Code::Numpad8, "Kp8"),
    (Code::Numpad9, "Kp9"),
    (Code::F1, "F1"),
    (Code::F2, "F2"),
    (Code::F3, "F3"),
    (Code::F4, "F4"),
    (Code::F5, "F5"),
    (Code::F6, "F6"),
    (Code::F7, "F7"),
    (Code::F8, "F8"),
    (Code::F9, "F9"),
    (Code::F10, "F10"),
    (Code::F11, "F11"),
    (Code::F12, "F12"),
    (Code::F13, "F13"),
    (Code::F14, "F14"),
    (Code::F15, "F15"),
    (Code::F16, "F16"),
    (Code::F17, "F17"),
    (Code::F18, "F18"),
    (Code::F19, "F19"),
    (Code::F20, "F20"),
    (Code::F21, "F21"),
    (Code::F22, "F22"),
    (Code::F23, "F23"),
    (Code::F24, "F24"),
    (Code::F25, "F25"),
    (Code::F26, "F26"),
    (Code::F27, "F27"),
    (Code::F28, "F28"),
    (Code::F29, "F29"),
    (Code::F30, "F30"),
    (Code::F31, "F31"),
    (Code::F32, "F32"),
    (Code::F33, "F33"),
    (Code::F34, "F34"),
    (Code::F35, "F35"),
    (Code::Escape, "Escape"),
    (Code::Tab, "Tab"),
    (Code::Backspace, "Backspace"),
    (Code::Enter, "Enter"),
    (Code::Insert, "Insert"),
    (Code::Delete, "Delete"),
    (Code::Pause, "Pause"),
    (Code::Home, "Home"),
    (Code::End, "End"),
    (Code::PageUp, "PageUp"),
    (Code::PageDown, "PageDown"),
    (Code::CapsLock, "CapsLock"),
    (Code::NumLock, "NumLock"),
    (Code::ScrollLock, "ScrollLock"),
    (Code::Space, "Space"),
    (Code::Comma, "Comma"),
    (Code::Minus, "Minus"),
    (Code::Period, "Period"),
    (Code::Slash, "Slash"),
    (Code::Semicolon, "Semicolon"),
    (Code::Equal, "Equal"),
    (Code::BracketLeft, "BracketLeft"),
    (Code::Backslash, "Backslash"),
    (Code::BracketRight, "BracketRight"),
    (Code::Backquote, "Backquote"),
    (Code::NumpadEnter, "KpEnter"),
    (Code::NumpadAdd, "KpAdd"),
    (Code::NumpadSubtract, "KpSubtract"),
    (Code::NumpadMultiply, "KpMultiply"),
    (Code::NumpadDivide, "KpDivide"),
    (Code::NumpadDecimal, "KpPeriod"),
    (Code::ArrowLeft, "Left"),
    (Code::ArrowUp, "Up"),
    (Code::ArrowRight, "Right"),
    (Code::ArrowDown, "Down"),
    (Code::Quote, "Apostrophe"),
    (Code::ContextMenu, "Menu"),
    (Code::PrintScreen, "Print"),
    (Code::ShiftLeft, "Shift"),
    (Code::ShiftRight, "Shift"),
    (Code::ControlLeft, "Ctrl"),
    (Code::ControlRight, "Ctrl"),
    (Code::AltLeft, "Alt"),
    (Code::AltRight, "Alt"),
    (Code::SuperLeft, "Meta"),
    (Code::SuperRight, "Meta"),
];

fn named(code: Code) -> Option<&'static str> {
    let found = PLACES.iter().find(|(held, _)| *held == code);
    found.map(|(_, name)| *name)
}

/// The event of the key at `code` with `modifiers` held, none for a modifier.
fn key(code: Code, modifiers: keyboard::Modifiers) -> Option<InputEvent> {
    Some(InputEvent::Key {
        code: key_code(named(code)?)?,
        physical: true,
        modifiers: held_down(modifiers),
    })
}

const fn modifier(code: Code) -> bool {
    matches!(
        code,
        Code::ShiftLeft
            | Code::ShiftRight
            | Code::ControlLeft
            | Code::ControlRight
            | Code::AltLeft
            | Code::AltRight
            | Code::SuperLeft
            | Code::SuperRight
    )
}

fn held_down(modifiers: keyboard::Modifiers) -> Modifiers {
    Modifiers {
        ctrl: modifiers.control(),
        alt: modifiers.alt(),
        shift: modifiers.shift(),
        meta: modifiers.logo(),
    }
}

/// The engine's number of a mouse button, or of the way the wheel turned.
fn button(event: &mouse::Event) -> Option<u8> {
    match event {
        mouse::Event::ButtonPressed(pressed) => match pressed {
            Button::Left => Some(1),
            Button::Right => Some(2),
            Button::Middle => Some(3),
            Button::Back => Some(8),
            Button::Forward => Some(9),
            Button::Other(_) => None,
        },
        mouse::Event::WheelScrolled { delta } => {
            let (ScrollDelta::Lines { x, y } | ScrollDelta::Pixels { x, y }) = *delta;
            if y != 0.0 {
                Some(if y > 0.0 { 4 } else { 5 })
            } else if x != 0.0 {
                Some(if x > 0.0 { 6 } else { 7 })
            } else {
                None
            }
        }
        _ => None,
    }
}

/// What a keyboard event binds, keeping in `state` what is still held.
fn typed(state: &mut State, event: &keyboard::Event) -> Option<InputEvent> {
    match event {
        keyboard::Event::ModifiersChanged(modifiers) => {
            state.modifiers = *modifiers;
            None
        }
        keyboard::Event::KeyPressed {
            physical_key: Physical::Code(code),
            modifiers,
            repeat: false,
            ..
        } => {
            state.modifiers = *modifiers;
            if modifier(*code) {
                state.lone = Some(*code);
                None
            } else {
                state.lone = None;
                key(*code, *modifiers)
            }
        }
        keyboard::Event::KeyReleased {
            physical_key: Physical::Code(code),
            ..
        } if state.lone == Some(*code) => {
            state.lone = None;
            key(*code, keyboard::Modifiers::empty())
        }
        _ => None,
    }
}

/// What a box that sees these events binds.
#[cfg(test)]
pub(in crate::studio) fn typed_for_test(events: &[Event]) -> Vec<InputEvent> {
    let mut state = State::default();
    let taken = events.iter().filter_map(|event| match event {
        Event::Keyboard(event) => typed(&mut state, event),
        _ => None,
    });
    taken.collect()
}

impl<Message> Widget<Message, Theme, Renderer> for Capture<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let content = self.content.as_widget_mut();
        match tree.children.first_mut() {
            Some(child) => content.layout(child, renderer, limits),
            None => layout::Node::new(Size::ZERO),
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(child) = tree.children.first_mut() {
            let content = self.content.as_widget_mut();
            content.operate(child, layout, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let taken = match event {
            Event::Keyboard(event) => {
                shell.capture_event();
                typed(state, event)
            }
            Event::Mouse(event) if cursor.is_over(layout.bounds()) => {
                let taken = button(event).map(|button| InputEvent::Mouse {
                    button,
                    modifiers: held_down(state.modifiers),
                });
                if taken.is_some() {
                    shell.capture_event();
                }
                taken
            }
            _ => None,
        };
        if let Some(taken) = taken {
            shell.publish((self.take)(taken));
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if let Some(child) = tree.children.first() {
            let content = self.content.as_widget();
            content.draw(child, renderer, theme, style, layout, cursor, viewport);
        }
    }
}

impl<'a, Message: 'a> From<Capture<'a, Message>> for Element<'a, Message> {
    fn from(capture: Capture<'a, Message>) -> Self {
        Self::new(capture)
    }
}
