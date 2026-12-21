//! What a player or the game does to a quest: accept, abandon, turn in, fail.

use super::{QuestLog, QuestState, TurnInError};
use crate::book::Abandon;
use crate::ids::{MAX_OBJECTIVES, QuestId, RewardId};
use std::rc::Rc;

/// Why a quest could not be accepted or abandoned.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FlowError {
    Unknown,
    /// Not offered right now.
    NotAvailable,
    NotActive,
    /// The quest cannot be abandoned.
    Forbidden,
}

impl QuestLog {
    fn known(&self, quest: QuestId) -> Result<u32, FlowError> {
        self.state(quest).map(|_| quest.0).ok_or(FlowError::Unknown)
    }

    /// Takes an offered (or abandoned) quest.
    pub fn accept(&mut self, quest: QuestId) -> Result<(), FlowError> {
        let number = self.known(quest)?;
        if !matches!(
            self.state(quest),
            Some(QuestState::Available | QuestState::Abandoned)
        ) {
            return Err(FlowError::NotAvailable);
        }
        let limit = self.book.get(quest).and_then(|def| def.time_limit);
        if let Some(at) = self.deadline.get_mut(number as usize) {
            *at = limit.map_or(f64::INFINITY, |seconds| self.clock + seconds);
        }
        self.put(number, QuestState::Active);
        let was = self.ready(quest);
        self.follow_levels(number);
        self.settle(number, was);
        Ok(())
    }

    /// Gives a quest up, as its policy says.
    pub fn abandon(&mut self, quest: QuestId) -> Result<(), FlowError> {
        let number = self.known(quest)?;
        if self.state(quest) != Some(QuestState::Active) {
            return Err(FlowError::NotActive);
        }
        let policy = self.book.get(quest).map(|def| def.abandon);
        match policy {
            Some(Abandon::Forbidden) | None => return Err(FlowError::Forbidden),
            Some(Abandon::Reset) => {
                if let Some(counters) = self.counters.get_mut(number as usize) {
                    *counters = [0; MAX_OBJECTIVES];
                }
                if let Some(bits) = self.latched.get_mut(number as usize) {
                    *bits = 0;
                }
            }
            Some(Abandon::Keep) => {}
        }
        if let Some(at) = self.deadline.get_mut(number as usize) {
            *at = f64::INFINITY;
        }
        self.put(number, QuestState::Abandoned);
        Ok(())
    }

    /// Ends an active quest as failed.
    pub(super) fn fail(&mut self, quest: u32) {
        let after = self
            .book
            .quests
            .get(quest as usize)
            .and_then(|def| def.repeat_after);
        if let Some(at) = self.deadline.get_mut(quest as usize) {
            *at = after.map_or(f64::INFINITY, |seconds| self.clock + seconds);
        }
        self.put(quest, QuestState::Failed);
    }

    /// Whether the reward of a quest was paid: the mark outlives the quest being offered again.
    #[must_use]
    pub fn delivered(&self, quest: QuestId) -> bool {
        let at = usize::try_from(quest.0).ok();
        at.and_then(|at| self.done_once.get(at)).copied() == Some(true)
    }

    /// Whether replacing this log with `candidate` takes back a reward that was paid: the
    /// candidate was saved before the hand-in, so loading it would let the quest pay again.
    #[must_use]
    pub fn would_repay(&self, candidate: &Self) -> bool {
        (0..self.book.len())
            .filter_map(|at| u32::try_from(at).ok().map(QuestId))
            .any(|quest| {
                self.delivered(quest)
                    && !candidate.delivered(quest)
                    && self.book.get(quest).is_some_and(|def| def.reward.is_some())
            })
    }

    /// Completes a ready quest. `deliver` pays the reward and must do it whole
    /// or refuse; the quest is marked completed only after it said yes, so it
    /// is never completed with its reward undelivered. Events heard while it
    /// runs are not counted, which keeps a reward that raises events from
    /// feeding the quest that paid it.
    pub fn turn_in<E>(
        &mut self,
        quest: QuestId,
        deliver: impl FnOnce(Option<RewardId>) -> Result<(), E>,
    ) -> Result<(), TurnInError<E>> {
        if self.state(quest) != Some(QuestState::Active) || !self.ready(quest) {
            return Err(TurnInError::NotReady);
        }
        let Some(def) = self.book.get(quest) else {
            return Err(TurnInError::NotReady);
        };
        let (reward, after) = (def.reward, def.repeat_after);
        self.delivering = true;
        let paid = deliver(reward);
        self.delivering = false;
        paid.map_err(TurnInError::Refused)?;
        if let Some(done) = self.done_once.get_mut(quest.0 as usize) {
            *done = true;
        }
        if let Some(at) = self.deadline.get_mut(quest.0 as usize) {
            *at = after.map_or(f64::INFINITY, |seconds| self.clock + seconds);
        }
        self.put(quest.0, QuestState::Completed);
        let book = Rc::clone(&self.book);
        for dependent in book.dependents.get(quest.0 as usize).into_iter().flatten() {
            self.refresh(*dependent);
        }
        Ok(())
    }
}
