//! What a dialogue asks of presentation, and what comes back.

use crate::ids::SpeakerId;

/// A piece of text. The compiler writes the segments of the document; the core parses a
/// string only for the words of a translation (see `markup`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    /// The name a translation is asked by, in place of the line's own template. First of its
    /// line, and no part of what is shown.
    Key(&'static str),
    Plain(&'static str),
    /// The value of a variable, formatted by presentation.
    Variable(crate::ids::VarId),
    Pause(f32),
    /// Characters per second from here on.
    Speed(f32),
    /// An effect of the text (shake, wave), by the game's number.
    Effect(u16),
    /// A glossary entry, by number.
    Glossary(u16),
}

/// Most options one prompt offers.
pub const MAX_CHOICES: usize = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChoiceState {
    /// Not shown to anyone.
    Hidden,
    Enabled,
    /// Shown, and cannot be taken.
    Disabled,
}

/// One option of a dialogue: text only, kept in a `&'static` table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    pub text: &'static [Segment],
    /// Shown instead of `text` when disabled, if the dialogue gave one.
    pub disabled_text: Option<&'static [Segment]>,
}

/// The options of a prompt: the dialogue's table, and how each stands now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChoiceSet {
    table: &'static [Choice],
    enabled: u16,
    hidden: u16,
}

impl ChoiceSet {
    /// Every option enabled; `None` when the table is longer than `MAX_CHOICES`.
    #[must_use]
    pub fn new(table: &'static [Choice]) -> Option<Self> {
        if table.len() > MAX_CHOICES {
            return None;
        }
        let enabled = u16::try_from((1_u32 << table.len()) - 1).ok()?;
        Some(Self {
            table,
            enabled,
            hidden: 0,
        })
    }

    /// The options of a saved prompt: `enabled` and `hidden` are the masks that `masks` gave.
    /// `None` when they overlap or name an option the table does not have.
    #[must_use]
    pub fn restored(table: &'static [Choice], enabled: u16, hidden: u16) -> Option<Self> {
        let mut set = Self::new(table)?;
        let valid = set.enabled_mask();
        if enabled & hidden != 0 || (enabled | hidden) & !valid != 0 {
            return None;
        }
        set.enabled = enabled;
        set.hidden = hidden;
        Some(set)
    }

    /// Sets how option `index` stands; false when there is no such option.
    pub fn set(&mut self, index: usize, state: ChoiceState) -> bool {
        if index >= self.table.len() {
            return false;
        }
        let bit = 1_u16 << index;
        self.enabled &= !bit;
        self.hidden &= !bit;
        match state {
            ChoiceState::Enabled => self.enabled |= bit,
            ChoiceState::Hidden => self.hidden |= bit,
            ChoiceState::Disabled => {}
        }
        true
    }

    #[must_use]
    pub fn state(&self, index: usize) -> Option<ChoiceState> {
        if index >= self.table.len() {
            return None;
        }
        let bit = 1_u16 << index;
        Some(if self.hidden & bit != 0 {
            ChoiceState::Hidden
        } else if self.enabled & bit != 0 {
            ChoiceState::Enabled
        } else {
            ChoiceState::Disabled
        })
    }

    /// Every option with its number and state, hidden ones included: what the server holds.
    pub fn all(&self) -> impl Iterator<Item = (u8, &'static Choice, ChoiceState)> + '_ {
        self.table.iter().enumerate().filter_map(|(index, choice)| {
            let state = self.state(index)?;
            Some((u8::try_from(index).ok()?, choice, state))
        })
    }

    /// The options a player sees.
    pub fn visible(&self) -> impl Iterator<Item = (u8, &'static Choice, ChoiceState)> + '_ {
        self.all()
            .filter(|(_, _, state)| *state != ChoiceState::Hidden)
    }

    /// Bit `i` is set when option `i` can be taken.
    #[must_use]
    pub fn enabled_mask(&self) -> u16 {
        self.enabled & !self.hidden
    }

    /// What goes over the wire: both sides hold the dialogue's table, so a client
    /// needs only these two masks to show the same options.
    #[must_use]
    pub fn masks(&self) -> (u16, u16) {
        (self.enabled_mask(), self.hidden)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Prompt {
    Line {
        speaker: SpeakerId,
        portrait: u16,
        text: &'static [Segment],
        voice: Option<u32>,
    },
    Choices(ChoiceSet),
    Wait(f32),
    /// Until the game says this event key happened.
    WaitEvent(u32),
    /// A text the player types, kept in a variable.
    Input(crate::ids::VarId),
}

/// What presentation answers to a prompt.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// First step, or a line was read or a wait is over.
    Continue,
    Choose(u8),
    Text(String),
    /// The game says the event a `WaitEvent` prompt waits for happened.
    Event(u32),
    Cancel,
}
