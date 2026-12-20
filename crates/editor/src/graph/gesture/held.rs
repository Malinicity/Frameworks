//! A letter held while the empty canvas is clicked makes its node there
//! (canon UX-C06). One released without a click keeps the command it has.

use super::{Gesture, Interaction};
use crate::graph::GraphView;
use crate::studio::Message;
use iced::advanced::Shell;
use iced::{Point, keyboard};
use visual::graph::Position;

/// What a held letter makes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Made {
    Branch,
    Delay,
    Sequence,
    Gate,
    Each,
    Multi,
    Times,
    Once,
    Begin,
    Comment,
}

impl Made {
    pub const fn of(letter: char) -> Option<Self> {
        Some(match letter {
            'b' => Self::Branch,
            'd' => Self::Delay,
            's' => Self::Sequence,
            'g' => Self::Gate,
            'f' => Self::Each,
            'm' => Self::Multi,
            'n' => Self::Times,
            'o' => Self::Once,
            'p' => Self::Begin,
            'c' => Self::Comment,
            _ => return None,
        })
    }
}

/// The letter that is down, and whether a click has used it.
#[derive(Clone, Copy)]
pub struct Letter {
    letter: char,
    made: Made,
    used: bool,
}

fn latin(key: &keyboard::Key, physical: keyboard::key::Physical) -> Option<char> {
    key.to_latin(physical)
        .map(|letter| letter.to_ascii_lowercase())
}

impl Interaction {
    /// Take a key that is, or was, a held letter. Says whether it was one.
    pub(super) fn letter(
        &mut self,
        event: &keyboard::Event,
        ready: bool,
        shell: &mut Shell<'_, Message>,
    ) -> bool {
        match event {
            keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                repeat,
                ..
            } => {
                if !ready || !modifiers.is_empty() {
                    return false;
                }
                let Some((letter, made)) =
                    latin(key, *physical_key).and_then(|letter| Some((letter, Made::of(letter)?)))
                else {
                    return false;
                };
                if !*repeat {
                    self.held = Some(Letter {
                        letter,
                        made,
                        used: false,
                    });
                }
                shell.capture_event();
                true
            }
            keyboard::Event::KeyReleased {
                key,
                physical_key,
                location,
                modifiers,
                ..
            } => {
                let released = latin(key, *physical_key);
                let Some(held) = self.held.filter(|held| Some(held.letter) == released) else {
                    return false;
                };
                self.held = None;
                if !held.used {
                    let press = keyboard::Event::KeyPressed {
                        key: key.clone(),
                        modified_key: key.clone(),
                        physical_key: *physical_key,
                        location: *location,
                        modifiers: *modifiers,
                        text: None,
                        repeat: false,
                    };
                    if let Some(command) = crate::studio::shortcut(&press) {
                        shell.publish(Message::Shortcut(command));
                    }
                }
                shell.capture_event();
                true
            }
            keyboard::Event::ModifiersChanged(_) => false,
        }
    }

    /// Make what the held letter stands for where the canvas was pressed, if
    /// one is down and nothing is already being dragged.
    pub(super) fn made_at(
        &mut self,
        view: &GraphView<'_>,
        point: Point,
        shell: &mut Shell<'_, Message>,
    ) -> bool {
        if matches!(self.active, Some(Gesture::Pan { .. })) {
            return false;
        }
        let Some(held) = self.held.as_mut() else {
            return false;
        };
        held.used = true;
        let at = Position::new(point.x.round() as i32, point.y.round() as i32);
        shell.publish(Message::Create(view.tab, view.revision, held.made, at));
        true
    }
}
