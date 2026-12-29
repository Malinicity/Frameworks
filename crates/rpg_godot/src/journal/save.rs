//! Saving a journal and taking a saved one back.

use super::{QuestJournal, bags};
use crate::content::{current, fail, warn, why};
use godot::prelude::*;
use quest_core::QuestLog;
use std::rc::Rc;

#[godot_api(secondary)]
impl QuestJournal {
    #[func]
    pub fn save_bytes(&self) -> PackedByteArray {
        // A quest paid half way is not a state to keep.
        let saved = self
            .fresh_log()
            .filter(|log| !Self::at_work(log))
            .map(|log| log.borrow().to_bytes());
        match saved {
            Some(Ok(bytes)) => PackedByteArray::from(bytes),
            Some(Err(error)) => {
                fail(&["RPG: the journal was not saved: ", why(error), "."]);
                PackedByteArray::new()
            }
            None => PackedByteArray::new(),
        }
    }

    #[func]
    pub fn load_bytes(&mut self, bytes: PackedByteArray) -> bool {
        let Some(content) = current(&self.content) else {
            return false;
        };
        let Some(log) = self.log.as_ref() else {
            return false;
        };
        let log = Rc::clone(log);
        if Self::at_work(&log) {
            return false;
        }
        let read = QuestLog::from_bytes(Rc::clone(&content.book), bytes.as_slice());
        let mut loaded = match read {
            Ok(loaded) => loaded,
            Err(refused) => {
                warn(&[
                    "RPG: the saved journal was not loaded: ",
                    &refused.to_string(),
                    ".",
                ]);
                return false;
            }
        };
        if log.borrow().would_repay(&loaded) {
            warn(&[
                "RPG: the saved journal is from before a reward was paid; load the whole game.",
            ]);
            return false;
        }
        // What was saved is not what the owner is now: the levels that follow it are read again
        // before the record is taken, and a source that cannot be read refuses the record.
        let bag = self.follow_bags();
        let (Some(owner), Some(bridge)) = (self.owner, self.bridge.as_ref()) else {
            return false;
        };
        if !Self::read_world(bridge, &mut loaded, owner) {
            warn(&["RPG: the saved journal could not be checked against its owner."]);
            return false;
        }
        if !bags::restore_items(bag.as_ref(), &self.link.extras, &mut loaded, &content) {
            return false;
        }
        *log.borrow_mut() = loaded;
        self.announce();
        true
    }
}
