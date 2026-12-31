//! The record of a running tree, and why one was not written or taken. Around
//! the tree's own bytes it names the seed, the accepted queries, the mixer and
//! the query budget, so a run repeats only where it would answer the same.

use crate::fail;
use crate::queries::PROFILE;
use crate::runner::StateTreeRunner;
use crate::seek::Seek;
use godot::prelude::*;
use states_core::query::{Replay, SealError, seal, unseal};
use states_core::{Compiled, Persist};

/// Why the last save or restore did nothing.
#[derive(Clone, Copy)]
pub(crate) enum Refusal {
    /// It is acting, or a query or a task answer is not in yet: try again.
    Busy,
    /// Written for a tree, mixer or query budget that is not this one.
    Incompatible,
    Refused,
}

impl StateTreeRunner {
    fn record(&self) -> Result<Vec<u8>, Refusal> {
        // An event or a task answer that is not in the run yet would be lost.
        let waiting = !self.posted.is_empty() || !self.answered.is_empty();
        let talked = self.dialogue_over && !self.talking.is_empty();
        let cast = self.casts.owed();
        if self.lent || self.seeking.iter().any(Seek::owed) || waiting || talked || cast {
            return Err(Refusal::Busy);
        }
        let run = self.run.as_ref().ok_or(Refusal::Refused)?;
        let record = run.save().map_err(|_| Refusal::Refused)?;
        seal(&record, self.replay, PROFILE).map_err(|_| Refusal::Refused)
    }

    /// Put the record in place of the live run, which stays as it is when the
    /// record is not taken.
    fn take_record(&mut self, sealed: &[u8]) -> Result<(), Refusal> {
        if self.lent || self.seeking.iter().any(Seek::by_hand) {
            return Err(Refusal::Busy);
        }
        if !self.supplied(self.run.as_ref()) {
            return Err(Refusal::Refused);
        }
        let limit = <Compiled as Persist>::LIMIT;
        let (replay, record) = unseal(sealed, PROFILE, limit).map_err(|why| match why {
            SealError::Incompatible => Refusal::Incompatible,
            SealError::Record(_) => Refusal::Refused,
        })?;
        let live = self.run.take();
        let stopped = match live {
            Some(_) => None,
            None => self.kept.borrow_mut().take().map(|held| held.run),
        };
        let (was_live, was_kept) = (live.is_some(), stopped.is_some());
        let held = live.or(stopped).or_else(|| self.bound());
        let mut run = held.ok_or(Refusal::Refused)?;
        let before = run.active().last().copied();
        // What waits now was given to the live run; what arrives while this
        // restore is lent is for the restored one.
        let posted = self.posted.split_off(0);
        let answered = self.answered.split_off(0);
        let restored = self.lend(&mut run, |run, actor| run.restore(record, actor));
        match restored {
            Some(Ok(dropped)) => {
                self.run = Some(run);
                self.land(replay, before);
                self.say_cancelled(dropped.chain(posted));
                Ok(())
            }
            refused => {
                self.posted.splice(0..0, posted);
                self.answered.splice(0..0, answered);
                if was_kept {
                    self.keep_run(run);
                } else if was_live {
                    self.run = Some(run);
                }
                Err(match refused {
                    None => Refusal::Busy,
                    Some(Err(why)) if why.is_incompatible() => Refusal::Incompatible,
                    Some(_) => Refusal::Refused,
                })
            }
        }
    }

    /// Take up the run a record put in place.
    fn land(&mut self, replay: Replay, before: Option<states_core::StateId>) {
        // The queries of the states that were left, and what was not yet said
        // of the run being replaced.
        self.drop_seeks();
        self.ended.clear();
        self.turn = self.turn.wrapping_add(1);
        self.replay = replay;
        let name = self.tree_name.to_string();
        self.wait_for_restored(&name);
        self.wait_for_restored_casts(&name);
        self.announce(before, None);
    }
}

#[godot_api(secondary)]
impl StateTreeRunner {
    /// The running tree as bytes, empty when it cannot be saved now;
    /// `record_refusal` says why.
    #[func]
    pub fn save_state(&self) -> PackedByteArray {
        match self.record() {
            Ok(record) => {
                self.refusal.set(None);
                PackedByteArray::from(record.as_slice())
            }
            Err(why) => {
                self.refusal.set(Some(why));
                fail(match why {
                    Refusal::Busy if self.seeking.iter().any(Seek::owed) => {
                        "STATES: a query is still looking; save again once it answers."
                    }
                    _ => "STATES: there is no running tree to save, or it is acting.",
                });
                PackedByteArray::new()
            }
        }
    }

    /// Put a saved run in place of this one, without repeating what it did.
    /// When it is refused the live run stays; `record_refusal` says why.
    #[func]
    pub fn restore_state(&mut self, record: PackedByteArray) -> bool {
        let taken = self.take_record(record.as_slice());
        self.refusal.set(taken.err());
        if taken.is_err() {
            fail("STATES: the saved state was refused.");
        }
        taken.is_ok()
    }

    /// Why the last save or restore did nothing: empty after one that worked,
    /// "busy" while it acts, a query has not answered or an event or a task
    /// answer waits to be taken, "incompatible" for a record of a changed
    /// tree, mixer or query budget, "refused" otherwise.
    #[func]
    pub fn record_refusal(&self) -> GString {
        GString::from(match self.refusal.get() {
            None => "",
            Some(Refusal::Busy) => "busy",
            Some(Refusal::Incompatible) => "incompatible",
            Some(Refusal::Refused) => "refused",
        })
    }
}
