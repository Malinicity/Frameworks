//! The form before names: quests and levels by row number. Its signature was found to be that of
//! this content before it is read.

use super::super::{QuestLog, QuestState, small};
use crate::book::Book;
use crate::ids::MAX_OBJECTIVES;
use snapshot::{Reader, SnapshotError};
use std::rc::Rc;

pub(super) fn read(book: Rc<Book>, mut reader: Reader<'_>) -> Result<QuestLog, SnapshotError> {
    let mut log = QuestLog::new(Rc::clone(&book));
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
