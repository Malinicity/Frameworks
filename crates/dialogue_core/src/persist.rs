//! Byte snapshots: the memory a player carries, and a conversation under way.

use crate::ids::{ActorId, DialogueId, SpeakerId, StateId};
use crate::prompt::Prompt;
use crate::run::Library;
use crate::session::{
    Entry, HISTORY, MAX_ACTORS, MAX_DEPTH, MAX_LOCALS, MAX_TEXT_BYTES, MAX_TEXTS, Memory, Seen,
    Session,
};
use crate::value::Value;
use snapshot::{Reader, SnapshotError, Writer};

const MEMORY: u32 = u32::from_le_bytes(*b"DLM1");
const SESSION: u32 = u32::from_le_bytes(*b"DLS1");
/// Marks are kept at the point that presents a beat.
const VERSION: u16 = 3;
/// Marks were kept at the point the beat led to. The form before it does not name its content.
const LED_TO: u16 = 2;
/// The session records the prompt on screen with its origin and masks, so a load needs no replay.
const SESSION_VERSION: u16 = 2;
const SESSION_LIMIT: usize = 64 * 1024;

/// Why a conversation could not be taken back.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RestoreError {
    Snapshot(SnapshotError),
    /// The dialogue is not in the library.
    Unknown(DialogueId),
    /// The dialogue changed since the save: resuming would land in the wrong place.
    Changed(DialogueId),
    /// The keys that give its actions and conditions their meaning are not those of the save.
    Meaning,
}

impl From<SnapshotError> for RestoreError {
    fn from(error: SnapshotError) -> Self {
        Self::Snapshot(error)
    }
}

fn put_value(writer: &mut Writer, value: Option<Value>) {
    match value {
        None => writer.u8(0),
        Some(Value::Bool(flag)) => {
            writer.u8(1);
            writer.bool(flag);
        }
        Some(Value::Int(number)) => {
            writer.u8(2);
            writer.i64(number);
        }
        Some(Value::Float(number)) => {
            writer.u8(3);
            writer.u64(number.to_bits());
        }
        Some(Value::Choice(number)) => {
            writer.u8(4);
            writer.u16(number);
        }
        Some(Value::Text(place)) => {
            writer.u8(5);
            writer.u8(place);
        }
    }
}

fn read_value(reader: &mut Reader<'_>) -> Result<Option<Value>, SnapshotError> {
    Ok(match reader.u8()? {
        0 => None,
        1 => Some(Value::Bool(reader.bool()?)),
        2 => Some(Value::Int(reader.i64()?)),
        3 => {
            let number = f64::from_bits(reader.u64()?);
            if !number.is_finite() {
                return Err(SnapshotError::Invalid);
            }
            Some(Value::Float(number))
        }
        4 => Some(Value::Choice(reader.u16()?)),
        5 => Some(Value::Text(reader.u8()?)),
        _ => return Err(SnapshotError::Invalid),
    })
}

impl Memory {
    #[must_use]
    pub fn snapshot_limit(&self) -> usize {
        72 + self.vars.len() * 10 + self.visited.len() * 8
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, SnapshotError> {
        let mut writer = Writer::new(MEMORY, VERSION);
        if self.schema() == 0 {
            return Err(SnapshotError::Content);
        }
        writer.u64(self.schema());
        writer.u32(u32::try_from(self.vars.len()).map_err(|_| SnapshotError::TooLarge)?);
        for value in &self.vars {
            put_value(&mut writer, *value);
        }
        writer.u32(u32::try_from(self.visited.len()).map_err(|_| SnapshotError::TooLarge)?);
        for word in &self.visited {
            writer.u64(*word);
        }
        writer.finish()
    }

    /// Reads a snapshot into this memory, which must have the same shape; it
    /// is untouched when the record is refused. A record of version 2 is read
    /// through `library`: the answer is how many of its marks no single beat
    /// accounts for, which are dropped. A current record drops none.
    pub fn restore(
        &mut self,
        library: &dyn Library,
        bytes: &[u8],
    ) -> Result<usize, SnapshotError> {
        let mut reader = Reader::open(bytes, MEMORY, VERSION, self.snapshot_limit())?;
        let older = match reader.version() {
            VERSION => false,
            LED_TO => true,
            _ => return Err(SnapshotError::Version),
        };
        let schema = reader.u64()?;
        if schema == 0 || schema != self.schema() {
            return Err(SnapshotError::Content);
        }
        if reader.u32()? as usize != self.vars.len() {
            return Err(SnapshotError::Invalid);
        }
        let mut vars = Vec::with_capacity(self.vars.len());
        for _ in 0..self.vars.len() {
            let value = read_value(&mut reader)?;
            if matches!(value, Some(Value::Text(_))) {
                return Err(SnapshotError::Invalid);
            }
            vars.push(value);
        }
        if reader.u32()? as usize != self.visited.len() {
            return Err(SnapshotError::Invalid);
        }
        let mut visited = Vec::with_capacity(self.visited.len());
        for _ in 0..self.visited.len() {
            visited.push(reader.u64()?);
        }
        reader.end()?;
        let mut dropped = 0;
        if older {
            (visited, dropped) = self.presented(library, &visited);
        }
        self.vars = vars;
        self.visited = visited;
        Ok(dropped)
    }

    /// Marks kept where beats led, moved to the points that presented them, and how many
    /// could not be: a mark is moved only when exactly one prompt leads where it stands.
    fn presented(&self, library: &dyn Library, led: &[u64]) -> (Vec<u64>, usize) {
        let mut marks = vec![0; led.len()];
        let mut dropped: usize = led.iter().map(|word| word.count_ones() as usize).sum();
        for (dialogue, _, states) in &self.shape {
            let Some(script) = library.script(*dialogue) else {
                continue;
            };
            let points = || (0_u32..).map(StateId).take(*states);
            for to in points() {
                let marked = self
                    .bit(*dialogue, to)
                    .and_then(|(word, bit)| led.get(word).map(|held| held & bit != 0));
                if marked != Some(true) {
                    continue;
                }
                let mut shown = points()
                    .filter(|at| script.restore_prompt(*at, to, (0, 0)).is_some());
                if let (Some(at), None) = (shown.next(), shown.next())
                    && let Some((word, bit)) = self.bit(*dialogue, at)
                    && let Some(held) = marks.get_mut(word)
                {
                    *held |= bit;
                    dropped = dropped.saturating_sub(1);
                }
            }
        }
        (marks, dropped)
    }
}

impl Session {
    /// The conversation as it stands, tagged with the content of every dialogue it is inside of and
    /// with `meaning`: the signature of the keys that give the actions and conditions of the
    /// content their meaning (never zero).
    pub fn to_bytes(&self, library: &dyn Library, meaning: u64) -> Result<Vec<u8>, RestoreError> {
        if meaning == 0 {
            return Err(RestoreError::Meaning);
        }
        let hash = |id: DialogueId| {
            library
                .script(id)
                .map(|script| script.hash())
                .ok_or(RestoreError::Unknown(id))
        };
        let mut writer = Writer::new(SESSION, SESSION_VERSION);
        writer.u64(meaning);
        writer.u32(self.dialogue.0);
        writer.u64(hash(self.dialogue)?);
        writer.u32(self.state.0);
        writer.u8(self.depth);
        for frame in self.stack.iter().take(usize::from(self.depth)) {
            let (dialogue, state) = frame.ok_or(SnapshotError::Invalid)?;
            writer.u32(dialogue.0);
            writer.u64(hash(dialogue)?);
            writer.u32(state.0);
        }
        for value in self.locals {
            put_value(&mut writer, value);
        }
        writer.u8(u8::try_from(self.texts.len()).map_err(|_| SnapshotError::TooLarge)?);
        for text in &self.texts {
            writer.bytes(text.as_bytes())?;
        }
        for actor in self.actors {
            writer.bool(actor.is_some());
            writer.u32(actor.map_or(0, |actor| actor.0));
        }
        writer.u16(u16::try_from(self.recorded).map_err(|_| SnapshotError::TooLarge)?);
        for entry in self.history() {
            writer.u32(entry.dialogue.0);
            writer.u32(entry.state.0);
            match entry.seen {
                Seen::Line(speaker) => {
                    writer.u8(0);
                    writer.u32(u32::from(speaker.0));
                }
                Seen::Choice(index) => {
                    writer.u8(1);
                    writer.u32(u32::from(index));
                }
            }
        }
        let (origin, masks) = match self.pending {
            Some((origin, Prompt::Choices(set))) => (origin, set.masks()),
            Some((origin, _)) => (origin, (0, 0)),
            None => (StateId(0), (0, 0)),
        };
        writer.bool(self.pending.is_some());
        writer.u32(origin.0);
        writer.u16(masks.0);
        writer.u16(masks.1);
        writer.bool(self.ended);
        Ok(writer.finish()?)
    }

    /// A conversation from a snapshot, refused if any dialogue it is inside
    /// of has changed since.
    pub fn from_bytes(
        library: &dyn Library,
        meaning: u64,
        bytes: &[u8],
    ) -> Result<Self, RestoreError> {
        let mut reader = Reader::open(bytes, SESSION, SESSION_VERSION, SESSION_LIMIT)?;
        // An earlier record does not say which line was on screen: going on would be blind.
        if reader.version() != SESSION_VERSION {
            return Err(SnapshotError::Version.into());
        }
        if meaning == 0 || reader.u64()? != meaning {
            return Err(RestoreError::Meaning);
        }
        let checked = |id: DialogueId, hash: u64| match library.script(id) {
            None => Err(RestoreError::Unknown(id)),
            Some(script) if script.hash() != hash => Err(RestoreError::Changed(id)),
            Some(_) => Ok(()),
        };
        let dialogue = DialogueId(reader.u32()?);
        checked(dialogue, reader.u64()?)?;
        let mut session = Self::new(dialogue, StateId(reader.u32()?));
        session.depth = reader.u8()?;
        if usize::from(session.depth) > MAX_DEPTH {
            return Err(SnapshotError::Invalid.into());
        }
        for at in 0..usize::from(session.depth) {
            let frame = DialogueId(reader.u32()?);
            checked(frame, reader.u64()?)?;
            if let Some(slot) = session.stack.get_mut(at) {
                *slot = Some((frame, StateId(reader.u32()?)));
            }
        }
        for at in 0..MAX_LOCALS {
            if let Some(slot) = session.locals.get_mut(at) {
                *slot = read_value(&mut reader)?;
            }
        }
        let texts = usize::from(reader.u8()?);
        if texts > MAX_TEXTS {
            return Err(SnapshotError::Invalid.into());
        }
        for _ in 0..texts {
            let text = std::str::from_utf8(reader.bytes(MAX_TEXT_BYTES)?)
                .map_err(|_| SnapshotError::Invalid)?;
            session.texts.push(text.to_owned());
        }
        let held = |value: &Option<Value>| match value {
            Some(Value::Text(place)) => usize::from(*place) < texts,
            _ => true,
        };
        if !session.locals.iter().all(held) {
            return Err(SnapshotError::Invalid.into());
        }
        for role in 0..MAX_ACTORS {
            let present = reader.bool()?;
            let actor = reader.u32()?;
            if let Some(slot) = session.actors.get_mut(role) {
                *slot = present.then_some(ActorId(actor));
            }
        }
        let recorded = usize::from(reader.u16()?);
        if recorded > HISTORY {
            return Err(SnapshotError::Invalid.into());
        }
        for _ in 0..recorded {
            let (dialogue, state) = (DialogueId(reader.u32()?), StateId(reader.u32()?));
            let (kind, payload) = (reader.u8()?, reader.u32()?);
            let seen = match kind {
                0 => Seen::Line(SpeakerId(
                    u16::try_from(payload).map_err(|_| SnapshotError::Invalid)?,
                )),
                1 => Seen::Choice(u8::try_from(payload).map_err(|_| SnapshotError::Invalid)?),
                _ => return Err(SnapshotError::Invalid.into()),
            };
            let held = session.dialogue;
            let at = session.state;
            session.dialogue = dialogue;
            session.state = state;
            session.remember(seen);
            session.dialogue = held;
            session.state = at;
        }
        let present = reader.bool()?;
        let origin = StateId(reader.u32()?);
        let masks = (reader.u16()?, reader.u16()?);
        session.ended = reader.bool()?;
        reader.end()?;
        if present {
            let script = library
                .script(session.dialogue)
                .ok_or(RestoreError::Unknown(session.dialogue))?;
            let prompt = script
                .restore_prompt(origin, session.state, masks)
                .filter(|_| !session.ended)
                .ok_or(SnapshotError::Invalid)?;
            session.pending = Some((origin, prompt));
        } else if origin.0 != 0
            || masks != (0, 0)
            // Without a prompt an open conversation is one that has not begun.
            || (!session.ended
                && (session.state.0 != 0 || session.depth != 0 || session.recorded != 0))
        {
            return Err(SnapshotError::Invalid.into());
        }
        Ok(session)
    }
}

impl Entry {
    /// What this entry says, for a log shown to the player.
    #[must_use]
    pub fn seen(&self) -> Seen {
        self.seen
    }
}
