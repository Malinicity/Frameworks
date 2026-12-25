//! The editor of the keyboard shortcuts: what it is asked, what it keeps and
//! how a new chord is taken from the keyboard.

use super::{Chord, Clash, Keymap, ROWS, Slots, activate, with_active};
use crate::storage::Expect;
use crate::storage::shortcuts::{self as store, Line, Refused};
use crate::studio::files::{Action, Dialog, NO_FIELD_ID};
use crate::studio::{Message, Studio, keys};
use iced::keyboard::{self, Key, key::Named};
use iced::{Event, Task, event, window};
use std::path::{Path, PathBuf};

pub(in crate::studio) const SEARCH_ID: &str = "frameworks-shortcut-search";

/// What the dialog shows beside the list.
#[derive(Debug, Default)]
pub(in crate::studio) struct Form {
    pub query: String,
    /// The row and slot whose chord is being pressed.
    pub waiting: Option<(usize, usize)>,
    pub clash: Option<Clash>,
    /// Why the last change was not made.
    pub problem: Option<&'static str>,
}

#[derive(Clone, Copy, Debug)]
pub enum Press {
    Escape,
    Chord(Chord),
    Unsupported,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Query(String),
    Record(usize, usize),
    Key(Press),
    Remove(usize, usize),
    Reset(usize),
    ResetAll,
    /// Take the chord from the command that holds it.
    Reassign,
    Keep,
}

/// What listens in place of the shortcuts while a chord is being pressed.
pub(in crate::studio) fn recording(
    event: Event,
    status: event::Status,
    window: window::Id,
) -> Option<Message> {
    let Event::Keyboard(pressed) = &event else {
        return keys::unhandled(event, status, window);
    };
    let keyboard::Event::KeyPressed {
        key,
        physical_key,
        modifiers,
        repeat: false,
        ..
    } = pressed
    else {
        return None;
    };
    let press = match key {
        Key::Named(Named::Escape) => Press::Escape,
        // A modifier is part of the chord that follows it.
        Key::Named(Named::Control | Named::Shift | Named::Alt | Named::AltGraph | Named::Super) => {
            return None;
        }
        _ => match Chord::pressed(key, *physical_key, *modifiers) {
            Some(chord) if !modifiers.logo() => Press::Chord(chord),
            _ => Press::Unsupported,
        },
    };
    Some(Message::File(Action::Keys(Msg::Key(press))))
}

/// The stored changes, when every name and chord in them is known and no chord
/// is given twice.
fn stored(file: &Path) -> Result<(Keymap, Expect), Refused> {
    let (lines, expect) = store::read(file)?;
    let mut map = Keymap::DEFAULT;
    for line in lines {
        let row = ROWS
            .iter()
            .position(|row| row.name == line.command)
            .filter(|row| map.changed(*row).is_none())
            .ok_or(Refused::Damaged)?;
        let mut slots: Slots = [None; 2];
        for (slot, text) in slots.iter_mut().zip(&line.chords) {
            if let Some(text) = text {
                let chord = Chord::parse(text)
                    .filter(|chord| !chord.reserved() && !map.claimed(*chord))
                    .ok_or(Refused::Damaged)?;
                *slot = Some(chord);
            }
        }
        if slots[0].is_some() && slots[0] == slots[1] {
            return Err(Refused::Damaged);
        }
        map.restore(row, slots);
    }
    Ok((map, expect))
}

fn lines(map: &Keymap) -> Vec<Line> {
    let rows = ROWS.iter().enumerate();
    rows.filter_map(|(at, row)| {
        let slots = map.changed(at)?;
        Some(Line {
            command: row.name.to_owned(),
            chords: slots.map(|slot| slot.map(Chord::text)),
        })
    })
    .collect()
}

impl Studio {
    fn shortcut_file(&self) -> Option<PathBuf> {
        self.preferences.as_deref().map(store::file)
    }

    /// Put in force what is stored; the defaults when it is not taken.
    pub(in crate::studio) fn load_shortcuts(&mut self) {
        let read = self.shortcut_file().map(|file| stored(&file));
        match read {
            Some(Ok((map, _))) => activate(map),
            Some(Err(refused)) => {
                activate(Keymap::DEFAULT);
                self.status = refused.message();
            }
            None => activate(Keymap::DEFAULT),
        }
    }

    pub(in crate::studio) fn open_shortcuts(&mut self) -> Task<Message> {
        // Read again, so that a file that was put right is taken.
        let problem = match self.shortcut_file().map(|file| stored(&file)) {
            Some(Ok((map, _))) => {
                activate(map);
                None
            }
            Some(Err(refused)) => Some(refused.message()),
            None => None,
        };
        let form = Form {
            problem,
            ..Form::default()
        };
        self.files.ask(Dialog::Shortcuts(Box::new(form)));
        iced::widget::operation::focus(SEARCH_ID)
    }

    pub(in crate::studio) fn records_keys(&self) -> bool {
        matches!(&self.files.dialog, Some(Dialog::Shortcuts(form)) if form.waiting.is_some())
    }

    fn form(&mut self) -> Option<&mut Form> {
        match &mut self.files.dialog {
            Some(Dialog::Shortcuts(form)) => Some(form),
            _ => None,
        }
    }

    /// Make one change to the stored map and put the result in force.
    fn change_shortcuts(&mut self, edit: impl FnOnce(&mut Keymap) -> Result<(), Clash>) {
        let file = self.shortcut_file();
        let read = match &file {
            Some(file) => stored(file).map(|(map, expect)| (map, Some(expect))),
            None => Ok((with_active(Clone::clone), None)),
        };
        let (mut map, expect) = match read {
            Ok(read) => read,
            Err(refused) => return self.shortcuts_refused(refused.message()),
        };
        if let Err(clash) = edit(&mut map) {
            if let Some(form) = self.form() {
                form.clash = Some(clash);
            }
            return;
        }
        if let (Some(file), Some(expect)) = (&file, expect)
            && let Err(refused) = store::write(file, &lines(&map), expect)
        {
            return self.shortcuts_refused(refused.message());
        }
        activate(map);
        self.shortcuts_changed(file.is_some());
    }

    fn shortcuts_refused(&mut self, why: &'static str) {
        self.status = why;
        if let Some(form) = self.form() {
            form.problem = Some(why);
        }
    }

    fn shortcuts_changed(&mut self, kept: bool) {
        self.status = if kept {
            "Keyboard shortcuts saved"
        } else {
            "Keyboard shortcuts last until exit: there is no state folder"
        };
        if let Some(form) = self.form() {
            form.problem = None;
        }
    }

    fn reset_shortcuts(&mut self) {
        let file = self.shortcut_file();
        if let Some(file) = &file
            && let Err(refused) = store::reset(file)
        {
            return self.shortcuts_refused(refused.message());
        }
        activate(Keymap::DEFAULT);
        self.shortcuts_changed(file.is_some());
    }

    pub(in crate::studio) fn shortcuts_message(&mut self, message: Msg) -> Task<Message> {
        let Some(form) = self.form() else {
            return Task::none();
        };
        match message {
            Msg::Query(query) => form.query = query,
            Msg::Record(row, slot) => {
                form.waiting = Some((row, slot));
                form.clash = None;
                form.problem = None;
                // No field may type what is being assigned.
                return iced::widget::operation::focus(NO_FIELD_ID);
            }
            Msg::Key(press) => {
                let Some((row, slot)) = form.waiting else {
                    return Task::none();
                };
                match press {
                    Press::Escape => form.waiting = None,
                    Press::Chord(chord) if !chord.reserved() => {
                        form.waiting = None;
                        self.change_shortcuts(|map| {
                            let mut wanted = map.slots(row);
                            // One command does not hold a chord twice.
                            wanted = wanted.map(|held| held.filter(|held| *held != chord));
                            if let Some(held) = wanted.get_mut(slot) {
                                *held = Some(chord);
                            }
                            map.set(row, wanted)
                        });
                    }
                    Press::Chord(_) | Press::Unsupported => {
                        form.problem = Some("That key cannot be assigned · press another");
                    }
                }
            }
            Msg::Remove(row, slot) => {
                form.clash = None;
                self.change_shortcuts(|map| {
                    let mut wanted = map.slots(row);
                    if let Some(held) = wanted.get_mut(slot) {
                        *held = None;
                    }
                    map.set(row, wanted)
                });
            }
            Msg::Reset(row) => {
                form.clash = None;
                self.change_shortcuts(|map| map.reset(row));
            }
            Msg::ResetAll => {
                (form.clash, form.waiting) = (None, None);
                self.reset_shortcuts();
            }
            Msg::Reassign => {
                if let Some(clash) = form.clash.take() {
                    self.change_shortcuts(|map| map.reassign(clash));
                }
            }
            Msg::Keep => form.clash = None,
        }
        Task::none()
    }
}
