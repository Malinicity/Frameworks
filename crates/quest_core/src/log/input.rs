//! What the log hears: events, levels and the clock.

use super::{Notice, QuestLog, QuestState, read, small8};
use crate::book::{Failure, Goal, Mode};
use crate::ids::{EventKey, LevelKey, ObjectiveId, QuestId};
use std::rc::Rc;

impl QuestLog {
    /// Whether the order of the quest lets this objective count: in a sequential
    /// quest, the earlier required ones are done.
    fn in_turn(&self, quest: u32, objective: u8) -> bool {
        let Some(def) = self.book.quests.get(quest as usize) else {
            return false;
        };
        let id = QuestId(quest);
        def.mode == Mode::All
            || def
                .objectives
                .iter()
                .enumerate()
                .take(usize::from(objective))
                .all(|(at, earlier)| {
                    earlier.optional || self.objective_done(id, ObjectiveId(small8(at)))
                })
    }

    /// Emits `Ready` when a change made the quest ready.
    pub(super) fn settle(&mut self, quest: u32, was_ready: bool) {
        if !was_ready && self.ready(QuestId(quest)) {
            self.say(Notice::Ready(QuestId(quest)));
        }
    }

    fn set_count(&mut self, quest: u32, objective: u8, count: i32, target: i32) {
        let Some(slot) = self
            .counters
            .get_mut(quest as usize)
            .and_then(|held| held.get_mut(usize::from(objective)))
        else {
            return;
        };
        if *slot == count {
            return;
        }
        let reached = *slot < target && count >= target;
        *slot = count;
        self.say(Notice::Progress(
            QuestId(quest),
            ObjectiveId(objective),
            count,
        ));
        if reached {
            self.say(Notice::ObjectiveDone(
                QuestId(quest),
                ObjectiveId(objective),
            ));
        }
    }

    /// Counts an event of `key`, by `amount`.
    pub fn hear(&mut self, key: EventKey, amount: i32) {
        if self.delivering || amount <= 0 {
            return;
        }
        let book = Rc::clone(&self.book);
        for hook in book.by_event.of(key) {
            if self.state.get(hook.quest as usize) != Some(&QuestState::Active)
                || self.objective_done(QuestId(hook.quest), ObjectiveId(hook.objective))
                || !self.in_turn(hook.quest, hook.objective)
            {
                continue;
            }
            let Some(objective) = book
                .quests
                .get(hook.quest as usize)
                .and_then(|def| def.objectives.get(usize::from(hook.objective)))
            else {
                continue;
            };
            let was = self.ready(QuestId(hook.quest));
            let held = read(
                self.progress(QuestId(hook.quest), ObjectiveId(hook.objective))
                    .as_ref(),
            );
            self.set_count(
                hook.quest,
                hook.objective,
                held.saturating_add(amount).min(objective.target),
                objective.target,
            );
            // What this completed may open a level objective.
            self.follow_levels(hook.quest);
            self.settle(hook.quest, was);
        }
        for quest in book.fail_by_event.of(key) {
            if self.state.get(*quest as usize) == Some(&QuestState::Active) {
                self.fail(*quest);
            }
        }
    }

    /// Sets a level the game keeps; false when no quest names the key.
    pub fn set_level(&mut self, key: LevelKey, value: i32) -> bool {
        let book = Rc::clone(&self.book);
        let Some(users) = book.by_level.get(key.0 as usize) else {
            return false;
        };
        if let Some(slot) = self.levels.get_mut(key.0 as usize) {
            *slot = value;
        }
        for quest in users {
            self.refresh(*quest);
        }
        true
    }

    /// Looks at what a quest depends on and moves it accordingly.
    pub(super) fn refresh(&mut self, quest: u32) {
        let book = Rc::clone(&self.book);
        let Some(def) = book.quests.get(quest as usize) else {
            return;
        };
        match self.state.get(quest as usize).copied() {
            Some(QuestState::Locked | QuestState::Available) => {
                let want = if self.unlocked(quest) {
                    QuestState::Available
                } else {
                    QuestState::Locked
                };
                self.put(quest, want);
            }
            Some(QuestState::Active) => {
                let was = self.ready(QuestId(quest));
                self.follow_levels(quest);
                let failed = def.fail_when.iter().any(|failure| {
                    matches!(failure, Failure::Level { key, at_least } if self.level(*key) >= *at_least)
                });
                if failed {
                    self.fail(quest);
                } else {
                    self.settle(quest, was);
                }
            }
            _ => {}
        }
    }

    /// Brings the level objectives of an active quest up to the levels. One whose
    /// turn has not come counts nothing; a latched one stays done.
    pub(super) fn follow_levels(&mut self, quest: u32) {
        let book = Rc::clone(&self.book);
        let Some(def) = book.quests.get(quest as usize) else {
            return;
        };
        for (at, objective) in def.objectives.iter().enumerate() {
            let Goal::Level { key, latch } = objective.goal else {
                continue;
            };
            let at = small8(at);
            let value = self.level(key).clamp(0, objective.target);
            let bit = 1_u16 << at;
            let held = read(self.latched.get(quest as usize));
            let count = if latch && held & bit != 0 {
                objective.target
            } else if self.in_turn(quest, at) {
                value
            } else {
                0
            };
            if latch
                && count >= objective.target
                && let Some(bits) = self.latched.get_mut(quest as usize)
            {
                *bits |= bit;
            }
            self.set_count(quest, at, count, objective.target);
        }
    }

    /// Moves the clock; quests whose time ran out fail, and finished
    /// repeatable ones that waited long enough are offered again.
    pub fn tick(&mut self, seconds: f64) {
        if !seconds.is_finite() || seconds <= 0.0 {
            return;
        }
        self.clock += seconds;
        let book = Rc::clone(&self.book);
        for quest in &book.timed {
            let due = self
                .deadline
                .get(*quest as usize)
                .is_some_and(|at| self.clock >= *at);
            if due && self.state.get(*quest as usize) == Some(&QuestState::Active) {
                self.fail(*quest);
            }
        }
        for quest in &book.repeatable {
            let finished = matches!(
                self.state.get(*quest as usize),
                Some(QuestState::Completed | QuestState::Failed)
            );
            let due = self
                .deadline
                .get(*quest as usize)
                .is_some_and(|at| self.clock >= *at);
            if finished && due {
                self.reopen(*quest);
            }
        }
    }

    fn reopen(&mut self, quest: u32) {
        if let Some(counters) = self.counters.get_mut(quest as usize) {
            *counters = [0; crate::ids::MAX_OBJECTIVES];
        }
        if let Some(bits) = self.latched.get_mut(quest as usize) {
            *bits = 0;
        }
        if let Some(at) = self.deadline.get_mut(quest as usize) {
            *at = f64::INFINITY;
        }
        self.put(quest, QuestState::Locked);
        self.refresh(quest);
    }
}
