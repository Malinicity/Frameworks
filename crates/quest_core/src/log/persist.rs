//! The byte snapshot of a quest log: what a game's save record carries. Quests, objectives and
//! levels are named, and a record is checked name by name against the content of today. A quest
//! or an objective that nothing has happened to is left out, so the content may lose it freely.

use super::{QuestLog, QuestState, small};
use crate::book::{Book, Goal};
use crate::ids::{LevelKey, MAX_OBJECTIVES, QuestId};
use snapshot::{MAX_NAME, Reader, Resolved, SnapshotError, Writer};
use std::fmt;
use std::rc::Rc;

mod signed;

const KIND: u32 = u32::from_le_bytes(*b"QST1");
const VERSION: u16 = 3;
/// Quests and levels by number, under the signature of the content.
const SIGNED: u16 = 2;
const BYTES_PER_QUEST: usize =
    4 + MAX_NAME + 1 + 8 + 1 + 1 + MAX_OBJECTIVES * (4 + MAX_NAME + 8 + 1 + 1);
const BYTES_PER_LEVEL: usize = 4 + MAX_NAME + 8;
/// A record is read in full to say why it is refused, even when the content now has fewer.
const ROOM_TO_REFUSE: usize = 4096;

/// A journal that was not taken. The log it was to replace is as it was.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LoadError {
    /// Not a readable record: damaged, of another kind or version, or with a value out of range.
    Record(SnapshotError),
    /// A record of the earlier form, written for other content: it names nothing, so only the
    /// content it was signed for can read it.
    Signature,
    /// This content does not name what it holds, so no record can be matched to it.
    Unnamed,
    /// Names the content no longer has, with no row that says where they went.
    Unknown(Vec<String>),
}

impl From<SnapshotError> for LoadError {
    fn from(error: SnapshotError) -> Self {
        Self::Record(error)
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Record(error) => {
                out.write_str("the record is damaged, or is not of this kind and version (")?;
                fmt::Debug::fmt(error, out)?;
                out.write_str(")")
            }
            Self::Signature => out.write_str(
                "the record is of an earlier form and was written for other content than this",
            ),
            Self::Unnamed => out.write_str("the content does not name what it holds"),
            Self::Unknown(names) => {
                out.write_str("the content no longer has, and no moved row accounts for: ")?;
                out.write_str(&names.join(", "))
            }
        }
    }
}

fn note(unknown: &mut Vec<String>, listed: String) {
    if !unknown.contains(&listed) {
        unknown.push(listed);
    }
}

/// What a record says of one objective.
struct Kept {
    count: i32,
    done: bool,
    latched: bool,
}

impl QuestLog {
    /// The most bytes a snapshot of a log of this book can take.
    #[must_use]
    pub fn snapshot_limit(book: &Book) -> usize {
        72 + (book.len() + book.quest_names.moved_len()).max(ROOM_TO_REFUSE) * BYTES_PER_QUEST
            + (book.level_keys + book.level_names.moved_len()).max(ROOM_TO_REFUSE) * BYTES_PER_LEVEL
    }

    /// Whether anything has happened to a quest that a new log would not have.
    fn touched(&self, quest: usize) -> bool {
        !matches!(
            self.state.get(quest),
            Some(QuestState::Locked | QuestState::Available)
        ) || self.done_once.get(quest) == Some(&true)
            || self.latched.get(quest) != Some(&0)
            || self.counters.get(quest) != Some(&[0; MAX_OBJECTIVES])
    }

    /// States, counts, latches, deadlines and levels, by name. Refused with `Content` when the
    /// book does not name one of the things the record would hold.
    pub fn to_bytes(&self) -> Result<Vec<u8>, SnapshotError> {
        let mut writer = Writer::new(KIND, VERSION);
        writer.u64(self.clock.to_bits());
        let touched: Vec<usize> = (0..self.state.len())
            .filter(|quest| self.touched(*quest))
            .collect();
        writer.u32(small(touched.len()));
        for quest in touched {
            self.write_quest(&mut writer, quest)?;
        }
        let levels: Vec<(u32, i32)> = (0..)
            .zip(&self.levels)
            .filter(|(_, level)| **level != 0)
            .map(|(key, level)| (key, *level))
            .collect();
        writer.u32(small(levels.len()));
        for (key, level) in levels {
            let name = self.book.level_names.name(LevelKey(key));
            writer.bytes(name.ok_or(SnapshotError::Content)?.as_bytes())?;
            writer.i64(i64::from(level));
        }
        writer.finish()
    }

    fn write_quest(&self, writer: &mut Writer, quest: usize) -> Result<(), SnapshotError> {
        let id = QuestId(small(quest));
        let name = self.book.quest_name(id).ok_or(SnapshotError::Content)?;
        writer.bytes(name.as_bytes())?;
        let state = self.state.get(quest).ok_or(SnapshotError::Invalid)?;
        writer.u8(*state as u8);
        let deadline = self.deadline.get(quest).ok_or(SnapshotError::Invalid)?;
        writer.u64(deadline.to_bits());
        writer.bool(*self.done_once.get(quest).ok_or(SnapshotError::Invalid)?);
        let def = self.book.get(id).ok_or(SnapshotError::Invalid)?;
        let counts = self.counters.get(quest).ok_or(SnapshotError::Invalid)?;
        let latches = *self.latched.get(quest).ok_or(SnapshotError::Invalid)?;
        let moved: Vec<_> = def
            .objectives
            .iter()
            .zip(counts)
            .zip(0_u8..)
            .filter(|((_, count), at)| **count != 0 || latches >> at & 1 == 1)
            .collect();
        writer.u8(u8::try_from(moved.len()).map_err(|_| SnapshotError::TooLarge)?);
        for ((objective, count), at) in moved {
            let name = self
                .book
                .objective_names(quest)
                .and_then(|names| names.name(at))
                .ok_or(SnapshotError::Content)?;
            writer.bytes(name.as_bytes())?;
            writer.i64(i64::from(*count));
            writer.bool(*count >= objective.target);
            writer.bool(latches >> at & 1 == 1);
        }
        Ok(())
    }

    /// A log of this book from a snapshot, or the reason it cannot be one. Quests and objectives
    /// the content moved or removed are followed, progress is cut to the targets of today, and
    /// what was done stays done. Nothing of a refused record is kept.
    pub fn from_bytes(book: Rc<Book>, bytes: &[u8]) -> Result<Self, LoadError> {
        let mut reader = Reader::open(bytes, KIND, VERSION, Self::snapshot_limit(&book))?;
        match reader.version() {
            VERSION => Self::read_named(book, reader),
            SIGNED => {
                let schema = reader.u64()?;
                if schema == 0 || schema != book.schema() {
                    return Err(LoadError::Signature);
                }
                Ok(signed::read(book, reader)?)
            }
            _ => Err(SnapshotError::Version.into()),
        }
    }

    fn read_named(book: Rc<Book>, mut reader: Reader<'_>) -> Result<Self, LoadError> {
        let mut log = Self::new(Rc::clone(&book));
        log.clock = f64::from_bits(reader.u64()?);
        if !log.clock.is_finite() {
            return Err(SnapshotError::Invalid.into());
        }
        let mut unknown = Vec::new();
        let mut seen = vec![false; book.len()];
        let saved = reader.u32()?;
        // With nothing to match, a book that names nothing takes the record all the same.
        if saved > 0 && book.quest_names.is_empty() {
            return Err(LoadError::Unnamed);
        }
        for _ in 0..saved {
            log.read_quest(&mut reader, &mut seen, &mut unknown)?;
        }
        for _ in 0..reader.u32()? {
            let name = reader.name()?;
            let level = i32::try_from(reader.i64()?).map_err(|_| SnapshotError::Invalid)?;
            match book.level_names.resolve(name) {
                Resolved::Found(key) => {
                    // A level no quest asks about any more has nowhere to be kept.
                    if let Some(slot) = log.levels.get_mut(key.0 as usize) {
                        *slot = level;
                    }
                }
                Resolved::Removed => {}
                Resolved::Unknown => note(&mut unknown, ["level ", name].concat()),
            }
        }
        reader.end()?;
        if !unknown.is_empty() {
            return Err(LoadError::Unknown(unknown));
        }
        // What is offered, and what follows a level, is judged by the content of today.
        for quest in 0..book.len() {
            log.refresh(small(quest));
        }
        log.notices.clear();
        log.lost = 0;
        Ok(log)
    }

    fn read_quest(
        &mut self,
        reader: &mut Reader<'_>,
        seen: &mut [bool],
        unknown: &mut Vec<String>,
    ) -> Result<(), LoadError> {
        let book = Rc::clone(&self.book);
        let name = reader.name()?;
        let state = QuestState::from_index(reader.u8()?).ok_or(SnapshotError::Invalid)?;
        let deadline = f64::from_bits(reader.u64()?);
        if deadline.is_nan() {
            return Err(SnapshotError::Invalid.into());
        }
        let done_once = reader.bool()?;
        let found = match book.quest_names.resolve(name) {
            Resolved::Found(id) => Some(id),
            Resolved::Removed => None,
            Resolved::Unknown => {
                note(unknown, ["quest ", name].concat());
                None
            }
        };
        let at = found.and_then(|id| usize::try_from(id.0).ok());
        if let Some(slot) = at.and_then(|at| seen.get_mut(at))
            && std::mem::replace(slot, true)
        {
            return Err(SnapshotError::Invalid.into());
        }
        let count = usize::from(reader.u8()?);
        if count > MAX_OBJECTIVES {
            return Err(SnapshotError::Invalid.into());
        }
        let mut counts = [0; MAX_OBJECTIVES];
        let mut latches = 0_u16;
        let mut given = 0_u16;
        for _ in 0..count {
            let objective = reader.name()?;
            let kept = Kept {
                count: i32::try_from(reader.i64()?).map_err(|_| SnapshotError::Invalid)?,
                done: reader.bool()?,
                latched: reader.bool()?,
            };
            if kept.count < 0 {
                return Err(SnapshotError::Invalid.into());
            }
            let Some((at, def)) = at.and_then(|at| Some((at, book.quests.get(at)?))) else {
                continue;
            };
            let names = book.objective_names(at);
            let resolved = book.moved_objectives.follow(objective, |wanted| {
                match names.map(|names| names.resolve(wanted)) {
                    Some(Resolved::Found(number)) => Some(number),
                    _ => None,
                }
            });
            let number = match resolved {
                Resolved::Found(number) => number,
                Resolved::Removed => continue,
                Resolved::Unknown => {
                    note(unknown, ["objective ", name, "/", objective].concat());
                    continue;
                }
            };
            let place = usize::from(number);
            let (Some(def), Some(slot)) = (def.objectives.get(place), counts.get_mut(place)) else {
                return Err(SnapshotError::Invalid.into());
            };
            if given >> number & 1 == 1 {
                return Err(SnapshotError::Invalid.into());
            }
            given |= 1 << number;
            *slot = if kept.done {
                def.target
            } else {
                kept.count.min(def.target)
            };
            if kept.latched && matches!(def.goal, Goal::Level { latch: true, .. }) {
                latches |= 1 << number;
            }
        }
        if let Some((id, at)) = found.zip(at) {
            self.take_quest(id, at, state, deadline, done_once);
            if let Some(slot) = self.counters.get_mut(at) {
                *slot = counts;
            }
            if let Some(slot) = self.latched.get_mut(at) {
                *slot = latches;
            }
        }
        Ok(())
    }

    /// Stands a quest where it was saved, with the time limits it has today.
    fn take_quest(
        &mut self,
        id: QuestId,
        at: usize,
        state: QuestState,
        saved: f64,
        done_once: bool,
    ) {
        let limit = self.book.get(id).and_then(|def| match state {
            QuestState::Active => def.time_limit,
            QuestState::Completed | QuestState::Failed => def.repeat_after,
            _ => None,
        });
        let deadline = match limit {
            None => f64::INFINITY,
            Some(_) if saved.is_finite() => saved,
            Some(seconds) => self.clock + seconds,
        };
        if let Some(slot) = self.deadline.get_mut(at) {
            *slot = deadline;
        }
        if let Some(slot) = self.done_once.get_mut(at) {
            *slot = done_once;
        }
        self.put(id.0, state);
    }
}
