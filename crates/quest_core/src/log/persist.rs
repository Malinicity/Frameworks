//! The byte snapshot of a quest log: what a game's save record carries.

use super::{QuestLog, QuestState, small};
use crate::book::Book;
use crate::ids::MAX_OBJECTIVES;
use snapshot::{Reader, SnapshotError, Writer};
use std::rc::Rc;

const KIND: u32 = u32::from_le_bytes(*b"QST1");
const VERSION: u16 = 2;
const BYTES_PER_QUEST: usize = 1 + 8 * MAX_OBJECTIVES + 2 + 8 + 1;

impl QuestLog {
    /// The most bytes a snapshot of a log of this book can take.
    #[must_use]
    pub fn snapshot_limit(book: &Book) -> usize {
        72 + book.len() * BYTES_PER_QUEST + book.level_keys * 8
    }

    /// States, counts, latches, deadlines and levels.
    pub fn to_bytes(&self) -> Result<Vec<u8>, SnapshotError> {
        let mut writer = Writer::new(KIND, VERSION);
        if self.book.schema() == 0 {
            return Err(SnapshotError::Content);
        }
        writer.u64(self.book.schema());
        writer.u64(self.clock.to_bits());
        writer.u32(small(self.state.len()));
        for quest in 0..self.state.len() {
            let state = self
                .state
                .get(quest)
                .copied()
                .ok_or(SnapshotError::Invalid)?;
            writer.u8(state as u8);
            for count in self.counters.get(quest).ok_or(SnapshotError::Invalid)? {
                writer.i64(i64::from(*count));
            }
            writer.u16(
                self.latched
                    .get(quest)
                    .copied()
                    .ok_or(SnapshotError::Invalid)?,
            );
            writer.u64(
                self.deadline
                    .get(quest)
                    .copied()
                    .ok_or(SnapshotError::Invalid)?
                    .to_bits(),
            );
            writer.bool(
                self.done_once
                    .get(quest)
                    .copied()
                    .ok_or(SnapshotError::Invalid)?,
            );
        }
        writer.u32(small(self.levels.len()));
        for level in &self.levels {
            writer.i64(i64::from(*level));
        }
        writer.finish()
    }

    /// A log of this book from a snapshot, or the reason it cannot be one.
    pub fn from_bytes(book: Rc<Book>, bytes: &[u8]) -> Result<Self, SnapshotError> {
        let mut reader = Reader::open(bytes, KIND, VERSION, Self::snapshot_limit(&book))?;
        let schema = reader.u64()?;
        if reader.version() != VERSION {
            return Err(SnapshotError::Version);
        }
        if schema == 0 || schema != book.schema() {
            return Err(SnapshotError::Content);
        }
        let mut log = Self::new(Rc::clone(&book));
        log.clock = f64::from_bits(reader.u64()?);
        if !log.clock.is_finite() || reader.u32()? as usize != book.len() {
            return Err(SnapshotError::Invalid);
        }
        for list in &mut log.lists {
            list.clear();
        }
        for quest in 0..book.len() {
            let state = QuestState::from_index(reader.u8()?).ok_or(SnapshotError::Invalid)?;
            let def = book.quests.get(quest).ok_or(SnapshotError::Invalid)?;
            for at in 0..MAX_OBJECTIVES {
                let count = i32::try_from(reader.i64()?).map_err(|_| SnapshotError::Invalid)?;
                let limit = def
                    .objectives
                    .get(at)
                    .map_or(0, |objective| objective.target);
                if count < 0 || count > limit {
                    return Err(SnapshotError::Invalid);
                }
                if let Some(slot) = log
                    .counters
                    .get_mut(quest)
                    .and_then(|held| held.get_mut(at))
                {
                    *slot = count;
                }
            }
            let latched = reader.u16()?;
            if usize::from(latched) >> def.objectives.len() != 0 {
                return Err(SnapshotError::Invalid);
            }
            if let Some(slot) = log.latched.get_mut(quest) {
                *slot = latched;
            }
            let deadline = f64::from_bits(reader.u64()?);
            if deadline.is_nan() {
                return Err(SnapshotError::Invalid);
            }
            if let Some(slot) = log.deadline.get_mut(quest) {
                *slot = deadline;
            }
            let done = reader.bool()?;
            if let Some(slot) = log.done_once.get_mut(quest) {
                *slot = done;
            }
            if let Some(list) = log.lists.get_mut(state as usize) {
                if let Some(slot) = log.place.get_mut(quest) {
                    *slot = small(list.len());
                }
                list.push(small(quest));
            }
            if let Some(slot) = log.state.get_mut(quest) {
                *slot = state;
            }
        }
        if reader.u32()? as usize != log.levels.len() {
            return Err(SnapshotError::Invalid);
        }
        for at in 0..log.levels.len() {
            let level = i32::try_from(reader.i64()?).map_err(|_| SnapshotError::Invalid)?;
            if let Some(slot) = log.levels.get_mut(at) {
                *slot = level;
            }
        }
        reader.end()?;
        log.notices.clear();
        Ok(log)
    }
}
