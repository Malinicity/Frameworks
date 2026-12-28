//! The memory a player carries. A record keeps the seed of its random ways and how many each
//! dialogue has taken, the saved numbers by their number, which the author of the dialogues
//! gave them, and what was seen by the name of its dialogue and the identity of the point, so
//! that a change to the dialogues moves no mark.

use super::{put_value, read_value};
use crate::ids::{DialogueId, StateId};
use crate::run::Library;
use crate::session::{Memory, Named};
use crate::value::Value;
use snapshot::{Moved, NameError, Reader, Resolved, SnapshotError, Writer};

const KIND: u32 = u32::from_le_bytes(*b"DLM1");
const VERSION: u16 = 5;
/// The same without the seed and the count of random ways.
const UNSEEDED: u16 = 4;
/// Marks by position, at the point that presents a beat, under the signature of the content.
const POSITIONAL: u16 = 3;
/// Marks by position, at the point the beat led to. The form before it does not name its content.
const LED_TO: u16 = 2;
/// Room for what a record holds that the content no longer has, which is read to be dropped.
const ROOM_TO_DROP: usize = 1 << 22;

impl Memory {
    /// The same memory with what a saved record calls one of its dialogues: its name, and the
    /// identity of every point that can be marked.
    pub fn with_dialogue(
        mut self,
        dialogue: DialogueId,
        name: &str,
        points: &[(StateId, u64)],
    ) -> Result<Self, NameError> {
        NameError::check(name)?;
        if points
            .iter()
            .any(|(state, _)| self.bit(dialogue, *state).is_none())
            || !self.shape.iter().any(|(id, ..)| *id == dialogue)
        {
            return Err(NameError::Unmatched);
        }
        let twice = points.iter().enumerate().any(|(at, (state, identity))| {
            points
                .iter()
                .take(at)
                .any(|(other, held)| other == state || held == identity)
        });
        if twice
            || self
                .named
                .iter()
                .any(|held| held.dialogue == dialogue || &*held.name == name)
        {
            return Err(NameError::Repeated);
        }
        self.named.push(Named {
            dialogue,
            name: name.into(),
            points: points.to_vec(),
        });
        Ok(self)
    }

    /// Dialogues renamed or removed since records were written: old name and new name, where an
    /// empty new name drops what was seen of it.
    #[must_use]
    pub fn with_moved(mut self, rows: &[(&str, &str)]) -> Self {
        self.moved = Moved::new(rows);
        self
    }

    #[must_use]
    pub fn snapshot_limit(&self) -> usize {
        ROOM_TO_DROP + self.vars.len() * 10 + self.visited.len() * 64 * 8
    }

    /// The identities of the marked points of a dialogue; `Content` when one has none.
    fn marked(
        &self,
        dialogue: DialogueId,
        states: usize,
    ) -> Result<(Option<&str>, Vec<u64>), SnapshotError> {
        let named = self.named.iter().find(|held| held.dialogue == dialogue);
        let mut marked = Vec::new();
        for state in (0_u32..).map(StateId).take(states) {
            if !self.visited(dialogue, state) {
                continue;
            }
            let identity = named
                .and_then(|named| named.points.iter().find(|(at, _)| *at == state))
                .map(|(_, identity)| *identity);
            marked.push(identity.ok_or(SnapshotError::Content)?);
        }
        Ok((named.map(|named| &*named.name), marked))
    }

    /// Refused with `Content` when something seen has no name or identity to be kept under.
    pub fn to_bytes(&self) -> Result<Vec<u8>, SnapshotError> {
        let count = |value: usize| u32::try_from(value).map_err(|_| SnapshotError::TooLarge);
        let mut writer = Writer::new(KIND, VERSION);
        writer.u64(self.seed);
        writer.u32(count(self.vars.len())?);
        for value in &self.vars {
            put_value(&mut writer, *value);
        }
        let mut seen = Vec::new();
        for ((dialogue, _, states), picks) in self.shape.iter().zip(&self.picks) {
            let (name, marked) = self.marked(*dialogue, *states)?;
            if !marked.is_empty() || *picks > 0 {
                seen.push((name.ok_or(SnapshotError::Content)?, *picks, marked));
            }
        }
        writer.u32(count(seen.len())?);
        for (name, picks, marked) in seen {
            writer.name(name)?;
            writer.u32(picks);
            writer.u32(count(marked.len())?);
            for identity in marked {
                writer.u64(identity);
            }
        }
        writer.finish()
    }

    /// Reads a snapshot into this memory, which is untouched when the record is refused. The
    /// answer is how many of its saved numbers and marks the content no longer has, which are
    /// dropped. A record of an earlier form is taken only under the signature it was saved
    /// under; one of version 2 is read through `library`, and also drops the marks no single
    /// beat accounts for.
    pub fn restore(&mut self, library: &dyn Library, bytes: &[u8]) -> Result<usize, SnapshotError> {
        let mut reader = Reader::open(bytes, KIND, VERSION, self.snapshot_limit())?;
        match reader.version() {
            version @ (VERSION | UNSEEDED) => self.restore_named(reader, version == VERSION),
            version @ (POSITIONAL | LED_TO) => {
                let schema = reader.u64()?;
                if schema == 0 || schema != self.schema() {
                    return Err(SnapshotError::Content);
                }
                if reader.u32()? as usize != self.vars.len() {
                    return Err(SnapshotError::Invalid);
                }
                let (vars, _) = self.read_vars(&mut reader, self.vars.len())?;
                if reader.u32()? as usize != self.visited.len() {
                    return Err(SnapshotError::Invalid);
                }
                let mut visited = Vec::with_capacity(self.visited.len());
                for _ in 0..self.visited.len() {
                    visited.push(reader.u64()?);
                }
                reader.end()?;
                let mut dropped = 0;
                if version == LED_TO {
                    (visited, dropped) = self.presented(library, &visited);
                }
                self.vars = vars;
                self.visited = visited;
                self.picks.fill(0);
                Ok(dropped)
            }
            _ => Err(SnapshotError::Version),
        }
    }

    /// The numbers of a record, and how many of them there is no place for any more.
    fn read_vars(
        &self,
        reader: &mut Reader<'_>,
        saved: usize,
    ) -> Result<(Vec<Option<Value>>, usize), SnapshotError> {
        let mut vars = vec![None; self.vars.len()];
        let mut dropped = 0;
        for number in 0..saved {
            let value = read_value(reader)?;
            if matches!(value, Some(Value::Text(_))) {
                return Err(SnapshotError::Invalid);
            }
            match vars.get_mut(number) {
                Some(slot) => *slot = value,
                None => dropped += usize::from(value.is_some()),
            }
        }
        Ok((vars, dropped))
    }

    fn restore_named(
        &mut self,
        mut reader: Reader<'_>,
        seeded: bool,
    ) -> Result<usize, SnapshotError> {
        let seed = if seeded { reader.u64()? } else { self.seed };
        let saved = reader.u32()? as usize;
        if saved > usize::from(u16::MAX) + 1 {
            return Err(SnapshotError::Invalid);
        }
        let (vars, mut dropped) = self.read_vars(&mut reader, saved)?;
        let mut visited = vec![0; self.visited.len()];
        let mut picks = vec![0; self.picks.len()];
        let dialogues = reader.u32()?;
        // A memory whose dialogues have no name would drop all of it: it takes none.
        if dialogues > 0 && self.named.is_empty() {
            return Err(SnapshotError::Content);
        }
        for _ in 0..dialogues {
            let name = reader.name()?;
            let dialogue = match self.moved.follow(name, |wanted| {
                self.named.iter().find(|held| &*held.name == wanted)
            }) {
                Resolved::Found(named) => Some(named),
                // What was removed, or renamed with no row, is dropped and counted.
                Resolved::Removed | Resolved::Unknown => None,
            };
            let taken = if seeded { reader.u32()? } else { 0 };
            let at = dialogue
                .and_then(|named| self.shape.iter().position(|(id, ..)| *id == named.dialogue));
            if let Some(held) = at.and_then(|at| picks.get_mut(at)) {
                *held = taken;
            }
            for _ in 0..reader.u32()? {
                let identity = reader.u64()?;
                let place = dialogue.and_then(|named| {
                    let (state, _) = named.points.iter().find(|(_, held)| *held == identity)?;
                    self.bit(named.dialogue, *state)
                });
                match place.and_then(|(word, bit)| Some((visited.get_mut(word)?, bit))) {
                    Some((held, bit)) => *held |= bit,
                    None => dropped += 1,
                }
            }
        }
        reader.end()?;
        self.seed = seed;
        self.vars = vars;
        self.visited = visited;
        self.picks = picks;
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
                let mut shown =
                    points().filter(|at| script.restore_prompt(*at, to, (0, 0)).is_some());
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
