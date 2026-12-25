//! Keyboard shortcuts: one list of commands with their chords, and what the
//! user changed of it. A chord belongs to one command; only the differences
//! from the defaults are kept.

mod dialog;
mod table;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub(super) use dialog::Press;
pub(super) use dialog::{Form, Msg, SEARCH_ID, recording};
pub(super) use table::{ROWS, Row};

use super::Command;
use super::files::FileCommand;
use iced::keyboard::{self, Key, key::Named};

const COUNT: usize = ROWS.len();
const CTRL: &str = "Ctrl+";
const ALT: &str = "Alt+";
const SHIFT: &str = "Shift+";

/// The keys that have a name and can be assigned. Escape and Enter are not
/// among them: they answer what is on screen.
const NAMED: [(Named, &str); 23] = [
    (Named::ArrowLeft, "Left"),
    (Named::ArrowRight, "Right"),
    (Named::ArrowUp, "Up"),
    (Named::ArrowDown, "Down"),
    (Named::PageUp, "PgUp"),
    (Named::PageDown, "PgDn"),
    (Named::Home, "Home"),
    (Named::End, "End"),
    (Named::Insert, "Ins"),
    (Named::Delete, "Del"),
    (Named::Backspace, "Backspace"),
    (Named::Space, "Space"),
    (Named::Tab, "Tab"),
    (Named::F1, "F1"),
    (Named::F2, "F2"),
    (Named::F3, "F3"),
    (Named::F4, "F4"),
    (Named::F5, "F5"),
    (Named::F6, "F6"),
    (Named::F7, "F7"),
    (Named::F8, "F8"),
    (Named::F9, "F9"),
    (Named::F10, "F10"),
];

/// F11 and F12, apart so that the table above stays in its order.
const MORE: [(Named, &str); 2] = [(Named::F11, "F11"), (Named::F12, "F12")];

fn names() -> impl Iterator<Item = &'static (Named, &'static str)> {
    NAMED.iter().chain(MORE.iter())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Held {
    Named(Named),
    /// A printed character, letters in lower case.
    Character(char),
}

/// A key with the modifiers held for it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Chord {
    key: Held,
    ctrl: bool,
    alt: bool,
    shift: bool,
}

impl Chord {
    const fn bare(key: Held) -> Self {
        Self {
            key,
            ctrl: false,
            alt: false,
            shift: false,
        }
    }

    pub(super) const fn letter(character: char) -> Self {
        Self::bare(Held::Character(character))
    }

    pub(super) const fn named(key: Named) -> Self {
        Self::bare(Held::Named(key))
    }

    pub(super) const fn ctrl(mut self) -> Self {
        self.ctrl = true;
        self
    }

    pub(super) const fn alt(mut self) -> Self {
        self.alt = true;
        self
    }

    pub(super) const fn shift(mut self) -> Self {
        self.shift = true;
        self
    }

    fn held(self, modifiers: keyboard::Modifiers) -> Self {
        Self {
            ctrl: modifiers.command(),
            alt: modifiers.alt(),
            shift: modifiers.shift(),
            ..self
        }
    }

    /// What a press is, when it is of a key that can be assigned.
    fn pressed(
        key: &Key,
        physical: keyboard::key::Physical,
        modifiers: keyboard::Modifiers,
    ) -> Option<Self> {
        let chord = match key.as_ref() {
            Key::Named(named) => {
                names().find(|(held, _)| *held == named)?;
                Self::named(named)
            }
            _ => {
                let character = key.to_latin(physical)?.to_ascii_lowercase();
                character.is_ascii_graphic().then_some(())?;
                Self::letter(character)
            }
        };
        Some(chord.held(modifiers))
    }

    /// Tab moves between controls and Alt+F4 is the system's.
    pub(super) fn reserved(self) -> bool {
        match self.key {
            Held::Named(Named::Tab) => !self.ctrl && !self.alt,
            Held::Named(Named::F4) => self.alt && !self.ctrl && !self.shift,
            _ => false,
        }
    }

    pub(super) fn text(self) -> String {
        let mut text = [
            if self.ctrl { CTRL } else { "" },
            if self.alt { ALT } else { "" },
            if self.shift { SHIFT } else { "" },
        ]
        .concat();
        match self.key {
            Held::Character(character) => text.push(character.to_ascii_uppercase()),
            Held::Named(named) => {
                if let Some((_, name)) = names().find(|(held, _)| *held == named) {
                    text.push_str(name);
                }
            }
        }
        text
    }

    /// The reverse of [`Chord::text`].
    pub(super) fn parse(text: &str) -> Option<Self> {
        let strip = |rest: &str, prefix| match rest.strip_prefix(prefix) {
            Some(after) => (after.to_owned(), true),
            None => (rest.to_owned(), false),
        };
        let (rest, ctrl) = strip(text, CTRL);
        let (rest, alt) = strip(&rest, ALT);
        let (rest, shift) = strip(&rest, SHIFT);
        let mut characters = rest.chars();
        let key = match (characters.next(), characters.next()) {
            (Some(character), None) if character.is_ascii_graphic() => {
                Held::Character(character.to_ascii_lowercase())
            }
            _ => Held::Named(names().find(|(_, name)| *name == rest)?.0),
        };
        Some(Self {
            key,
            ctrl,
            alt,
            shift,
        })
    }
}

/// The first chord of a command and its alternative.
pub(super) type Slots = [Option<Chord>; 2];

/// What was asked for a row, when other commands hold some of those chords.
#[derive(Clone, Copy, Debug)]
pub(super) struct Clash {
    pub row: usize,
    pub wanted: Slots,
    /// The command that holds each wanted chord, when another one does.
    holders: [Option<usize>; 2],
}

impl Clash {
    /// Each chord that is taken, with the command that holds it.
    pub(super) fn taken(self) -> impl Iterator<Item = (Chord, usize)> {
        self.wanted
            .into_iter()
            .zip(self.holders)
            .filter_map(|(chord, holder)| Some((chord?, holder?)))
    }
}

/// What the user changed. A row without a change has its default, less any
/// chord the user gave to another command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Keymap {
    changed: [Option<Slots>; COUNT],
}

fn default_of(row: usize) -> Slots {
    ROWS.get(row).map_or([None; 2], |row| row.keys)
}

impl Keymap {
    pub(super) const DEFAULT: Self = Self {
        changed: [None; COUNT],
    };

    pub(super) fn changed(&self, row: usize) -> Option<Slots> {
        self.changed.get(row).copied().flatten()
    }

    fn claimed(&self, chord: Chord) -> bool {
        let mut slots = self.changed.iter().flatten();
        slots.any(|slots| slots.contains(&Some(chord)))
    }

    pub(super) fn slots(&self, row: usize) -> Slots {
        match self.changed(row) {
            Some(slots) => slots,
            None => default_of(row).map(|slot| slot.filter(|chord| !self.claimed(*chord))),
        }
    }

    /// The command a chord runs.
    pub(super) fn holder(&self, chord: Chord) -> Option<usize> {
        let chord = Some(chord);
        let chosen = self
            .changed
            .iter()
            .position(|held| held.is_some_and(|slots| slots.contains(&chord)));
        chosen.or_else(|| {
            let mut rows = ROWS.iter().zip(&self.changed);
            rows.position(|(row, changed)| changed.is_none() && row.keys.contains(&chord))
        })
    }

    /// Give a row a change as it is, such as one that was stored.
    pub(super) fn restore(&mut self, row: usize, slots: Slots) {
        if let Some(held) = self.changed.get_mut(row) {
            *held = Some(slots);
        }
    }

    /// Give `row` these chords, unless another command holds one of them.
    pub(super) fn set(&mut self, row: usize, wanted: Slots) -> Result<(), Clash> {
        let holders = wanted.map(|slot| {
            let chord = slot?;
            self.holder(chord).filter(|holder| *holder != row)
        });
        if holders.iter().any(Option::is_some) {
            return Err(Clash {
                row,
                wanted,
                holders,
            });
        }
        if let Some(held) = self.changed.get_mut(row) {
            // What says what the default says is no difference.
            *held = (wanted != default_of(row)).then_some(wanted);
        }
        Ok(())
    }

    /// Take the chords from who holds them and give the row what it asked for.
    pub(super) fn reassign(&mut self, clash: Clash) -> Result<(), Clash> {
        for (chord, holder) in clash.taken() {
            let held = self.slots(holder);
            let left = held.map(|slot| slot.filter(|held| *held != chord));
            self.restore(holder, left);
        }
        self.set(clash.row, clash.wanted)
    }

    pub(super) fn reset(&mut self, row: usize) -> Result<(), Clash> {
        self.set(row, default_of(row))
    }

    /// The command a key press asks for.
    pub(super) fn command(&self, event: &keyboard::Event) -> Option<Command> {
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
        if modifiers.logo() && !modifiers.command() {
            return None;
        }
        let pressed = Chord::pressed(key, *physical_key, *modifiers);
        let row = pressed.and_then(|chord| self.holder(chord)).or_else(|| {
            // A sign that takes Shift on this layout, such as "+".
            let Key::Character(text) = modified_key else {
                return None;
            };
            let sign = text.chars().next().filter(char::is_ascii_punctuation)?;
            let mut chord = Chord::letter(sign).held(*modifiers);
            chord.shift = false;
            chord.ctrl.then(|| self.holder(chord)).flatten()
        })?;
        let command = ROWS.get(row)?.command;
        (!*repeat || matches!(command, Command::Nudge(_))).then_some(command)
    }
}

// What the keys do now, read by every place that takes a key press, as the one
// binding manager of the application. Tests have one each.
#[cfg(not(test))]
static ACTIVE: std::sync::RwLock<Keymap> = std::sync::RwLock::new(Keymap::DEFAULT);
#[cfg(test)]
thread_local! {
    static ACTIVE: std::cell::RefCell<Keymap> = const { std::cell::RefCell::new(Keymap::DEFAULT) };
}

#[cfg(not(test))]
pub(super) fn with_active<T>(read: impl FnOnce(&Keymap) -> T) -> T {
    match ACTIVE.read() {
        Ok(held) => read(&held),
        // The map is only ever replaced whole.
        Err(poisoned) => read(&poisoned.into_inner()),
    }
}

#[cfg(not(test))]
pub(super) fn activate(map: Keymap) {
    match ACTIVE.write() {
        Ok(mut held) => *held = map,
        Err(poisoned) => *poisoned.into_inner() = map,
    }
}

#[cfg(test)]
pub(super) fn with_active<T>(read: impl FnOnce(&Keymap) -> T) -> T {
    ACTIVE.with_borrow(read)
}

#[cfg(test)]
pub(super) fn activate(map: Keymap) {
    ACTIVE.set(map);
}

/// The row of a command, whatever its entry says of where to do it.
pub(super) fn row_of(command: Command) -> Option<usize> {
    let command = match command {
        Command::Reroute { .. } => Command::Reroute { hovered: true },
        Command::Paste(_) => Command::Paste(None),
        other => other,
    };
    ROWS.iter().position(|row| row.command == command)
}

fn chords(command: Command) -> Slots {
    row_of(command).map_or([None; 2], |row| with_active(|map| map.slots(row)))
}

/// The chord a menu or a list shows beside a command; empty when it has none.
pub(super) fn shown(command: Command) -> String {
    let [first, other] = chords(command);
    match first.or(other) {
        Some(chord) => chord.text(),
        // The system closes the window with it, whatever is assigned here.
        None if command == Command::File(FileCommand::Exit) => String::from("Alt+F4"),
        None => String::new(),
    }
}

/// The chord a hint inside a field shows: the alternative, when there is one.
pub(super) fn hint(command: Command) -> String {
    let [first, other] = chords(command);
    other.or(first).map_or_else(String::new, Chord::text)
}
