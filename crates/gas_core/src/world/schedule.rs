//! The clocks: seconds, turns, and the budget of ticks owed.

use super::{Notice, World};
use crate::effects::{ActiveEffect, DurationPolicy, EffectDefinition, RemovalReason};
use crate::identity::{EffectHandle, EntityId};
use crate::tags::TagId;
use std::rc::Rc;

/// Ticks one effect may pay in one update.
const TICKS_PER_EFFECT: u64 = 64;
/// Ticks one entity may pay in one update.
const TICKS_PER_ENTITY: u32 = 256;
/// Ticks all entities may pay in one frame.
const TICKS_PER_FRAME: u32 = 1024;

#[derive(Debug, Default)]
pub(super) struct FrameBudget {
    frame: Option<u64>,
    available: u32,
    rotation: usize,
}

impl World {
    /// Give the debtors of the last frame their share first.
    fn open_frame(&mut self, frame: u64) {
        self.budget.frame = Some(frame);
        self.budget.available = TICKS_PER_FRAME;
        // Nothing a frame opens with opens another: one list serves every frame.
        let mut debtors = std::mem::take(&mut self.scratch.debtors);
        for (slot, held) in self.entities.iter_mut().enumerate() {
            let Some(held) = held else {
                continue;
            };
            held.schedule.reserved = 0;
            held.schedule.claimed = None;
            // Clocks that count apart name their frames in ranges that do not
            // meet, so a debtor of another clock is not one of this one.
            let seen = held
                .schedule
                .seen
                .is_some_and(|seen| seen >= frame.saturating_sub(1) && seen <= frame);
            if seen && held.schedule.debt > 0 && !held.cleaning {
                debtors.push(slot);
            }
        }
        let count = debtors.len();
        if count == 0 {
            self.scratch.debtors = debtors;
            return;
        }
        let start = self.budget.rotation % count;
        let share = (TICKS_PER_FRAME / count as u32).max(1);
        for offset in 0..count {
            let Some(held) = debtors
                .get((start + offset) % count)
                .and_then(|slot| self.entities.get_mut(*slot))
                .and_then(Option::as_mut)
            else {
                continue;
            };
            let owed = held.schedule.debt.min(u64::from(TICKS_PER_ENTITY)) as u32;
            let quota = self.budget.available.min(share.min(owed));
            held.schedule.reserved = quota;
            self.budget.available -= quota;
            if self.budget.available == 0 {
                break;
            }
        }
        debtors.clear();
        self.scratch.debtors = debtors;
        let step = (TICKS_PER_FRAME as usize % count).max(1);
        self.budget.rotation = (start + step) % count;
    }

    fn claim(&mut self, entity: EntityId, frame: u64) -> u32 {
        if self.budget.frame != Some(frame) {
            self.open_frame(frame);
        }
        let available = self.budget.available;
        let Some(held) = self.entity_mut(entity) else {
            return 0;
        };
        held.schedule.seen = Some(frame);
        if held.schedule.claimed.is_some() {
            return 0;
        }
        let reserved = std::mem::take(&mut held.schedule.reserved);
        let extra = TICKS_PER_ENTITY.saturating_sub(reserved).min(available);
        held.schedule.claimed = Some(reserved + extra);
        self.budget.available -= extra;
        reserved + extra
    }

    fn release_budget(&mut self, entity: EntityId, frame: u64, unused: u32) {
        if self.budget.frame != Some(frame) {
            return;
        }
        let Some(held) = self.entity_mut(entity) else {
            return;
        };
        if let Some(claimed) = held.schedule.claimed.replace(0) {
            self.budget.available += unused.min(claimed);
        }
    }

    /// Pass `delta` seconds for an entity. Updates that name a frame share
    /// its budget of ticks. False when the step was refused: a delta that is
    /// negative or not a number, or an update from inside another one.
    pub fn advance(&mut self, entity: EntityId, delta: f64, frame: Option<u64>) -> bool {
        if !delta.is_finite() || delta < 0.0 {
            return false;
        }
        let Some(held) = self.entity_mut(entity) else {
            return false;
        };
        if held.schedule.advancing || held.cleaning {
            return false;
        }
        held.schedule.advancing = true;
        let (epoch, rotation) = (held.epoch, held.schedule.rotation);
        self.judge_restored(entity);
        self.advance_commands(entity, delta, frame);
        let list = self.all_effects(entity);
        let count = list.len();
        let shared = frame.filter(|_| count > 0);
        let quota = match shared {
            Some(frame) => self.claim(entity, frame),
            None => TICKS_PER_ENTITY,
        };
        if let Some(held) = self.entity_mut(entity) {
            held.schedule.remaining = quota;
            held.schedule.paid = 0;
            held.schedule.debt = 0;
        }
        for offset in 0..count {
            if self.entity(entity).is_none_or(|held| held.epoch != epoch) {
                break;
            }
            let index = count - 1 - (rotation + offset) % count;
            if let Some(handle) = list.get(index).copied() {
                self.advance_one(entity, handle, delta);
            }
        }
        self.recycle(list);
        let mut unused = 0;
        if let Some(held) = self.entity_mut(entity) {
            unused = held.schedule.remaining;
            if count > 0 && held.epoch == epoch {
                held.schedule.rotation = if unused == 0 {
                    (rotation + 1) % count
                } else {
                    0
                };
            }
            held.schedule.advancing = false;
        }
        if self.entity(entity).is_some_and(|held| held.epoch == epoch) {
            self.advance_tasks(entity, delta);
        }
        if let Some(frame) = shared {
            self.release_budget(entity, frame, unused);
        }
        true
    }

    /// Ticks the last update of an entity paid and left owed.
    pub fn tick_debt(&self, entity: EntityId) -> (u32, u64) {
        self.entity(entity)
            .map_or((0, 0), |held| (held.schedule.paid, held.schedule.debt))
    }

    fn all_effects(&mut self, entity: EntityId) -> Vec<EffectHandle> {
        let mut list = self.handle_list();
        if let Some(held) = self.entity(entity) {
            list.extend(held.effects.iter().filter_map(|active| active.handle()));
        }
        list
    }

    fn advance_one(&mut self, entity: EntityId, handle: EffectHandle, delta: f64) {
        let Some(active) = self.effect(handle) else {
            return;
        };
        let policy = active.policy();
        if policy == DurationPolicy::TurnBased {
            return;
        }
        let step = if policy == DurationPolicy::Duration {
            delta.min(active.time_remaining.max(0.0))
        } else {
            delta
        };
        let backlog = self.pay_ticks(entity, handle, step);
        if policy != DurationPolicy::Duration {
            return;
        }
        let Some(active) = self.effect_mut(handle) else {
            return;
        };
        active.time_remaining = (active.time_remaining - delta).max(0.0);
        if active.time_remaining <= 0.0 && backlog == 0 {
            self.expire(entity, handle);
        }
    }

    fn skip_ticks(&mut self, handle: EffectHandle, owed: u64) {
        if let Some(active) = self.effect_mut(handle) {
            active.consume_ticks(owed);
        }
    }

    /// Move the clock of an effect and run the ticks it can pay. Returns the
    /// ones still owed.
    fn pay_ticks(&mut self, entity: EntityId, handle: EffectHandle, delta: f64) -> u64 {
        let Some(active) = self.effect_mut(handle) else {
            return 0;
        };
        let owed = active.advance_clock(delta);
        if !active.is_periodic() || !active.spec.period.is_finite() {
            return 0;
        }
        if active.inhibited {
            active.consume_ticks(owed);
            return 0;
        }
        let remaining = self
            .entity(entity)
            .map_or(0, |held| held.schedule.remaining);
        let payable = owed.min(TICKS_PER_EFFECT.min(u64::from(remaining)));
        let mut paid = 0;
        for _ in 0..payable {
            let Some(active) = self.effect(handle) else {
                return 0;
            };
            if active.inhibited {
                self.skip_ticks(handle, owed - paid);
                return 0;
            }
            if let Some(held) = self.entity_mut(entity) {
                held.schedule.remaining = held.schedule.remaining.saturating_sub(1);
                held.schedule.paid += 1;
            }
            self.tick(entity, handle);
            let Some(active) = self.effect_mut(handle) else {
                return 0;
            };
            active.consume_ticks(1);
            paid += 1;
            if active.inhibited {
                self.skip_ticks(handle, owed - paid);
                return 0;
            }
        }
        let backlog = owed - paid;
        if let Some(held) = self.entity_mut(entity) {
            held.schedule.debt += backlog;
        }
        self.report_backlog(entity, handle, backlog);
        backlog
    }

    /// Say once that an effect fell behind.
    fn report_backlog(&mut self, entity: EntityId, handle: EffectHandle, ticks: u64) {
        let Some(active) = self.effect_mut(handle) else {
            return;
        };
        let first = ticks > 0 && !active.behind;
        active.behind = ticks > 0;
        if first {
            self.emit(entity, Notice::TickBacklog { handle, ticks });
        }
    }

    /// Spend turns. Frames do not spend them. False when the step was refused:
    /// no turns, an entity that is gone, or a call from inside another advance.
    pub fn advance_turns(&mut self, entity: EntityId, turns: u32) -> bool {
        let Some(held) = self.entity_mut(entity) else {
            return false;
        };
        if turns == 0 || held.schedule.advancing || held.cleaning {
            return false;
        }
        held.schedule.advancing = true;
        let epoch = held.epoch;
        self.judge_restored(entity);
        for _ in 0..turns {
            if self.entity(entity).is_none_or(|held| held.epoch != epoch) {
                break;
            }
            let list = self.all_effects(entity);
            for index in (0..list.len()).rev() {
                if let Some(handle) = list.get(index).copied() {
                    self.advance_turn(entity, handle);
                }
            }
            self.recycle(list);
        }
        if let Some(held) = self.entity_mut(entity) {
            held.schedule.advancing = false;
        }
        true
    }

    fn turn_tick(&mut self, entity: EntityId, handle: EffectHandle, at_start: bool) {
        let due = self.effect(handle).is_some_and(|active| {
            active.is_periodic()
                && active.spec.definition.tick_on_turn_start == at_start
                && !active.inhibited
        });
        if due {
            self.tick(entity, handle);
            self.skip_ticks(handle, 1);
        }
    }

    fn advance_turn(&mut self, entity: EntityId, handle: EffectHandle) {
        if self
            .effect(handle)
            .is_none_or(|active| active.policy() != DurationPolicy::TurnBased)
        {
            return;
        }
        self.turn_tick(entity, handle, true);
        let Some(active) = self.effect_mut(handle) else {
            return;
        };
        active.turns_remaining = active.turns_remaining.saturating_sub(1);
        self.turn_tick(entity, handle, false);
        if self
            .effect(handle)
            .is_some_and(|active| active.turns_remaining == 0)
        {
            self.expire(entity, handle);
        }
    }

    /// Seconds left on the longest of the effects `picked` takes: infinite
    /// when one has no end, 0 when there is none or it counts turns.
    fn longest_remaining(&self, entity: EntityId, picked: impl Fn(&ActiveEffect) -> bool) -> f64 {
        let Some(held) = self.entity(entity) else {
            return 0.0;
        };
        held.effects
            .iter()
            .filter(|active| picked(active))
            .map(|active| match active.policy() {
                DurationPolicy::Infinite => f64::INFINITY,
                DurationPolicy::Duration => active.time_remaining,
                _ => 0.0,
            })
            .fold(0.0, f64::max)
    }

    /// The longest time left on a tag an effect grants; infinite if one
    /// grants it for good.
    pub fn tag_duration_remaining(&self, entity: EntityId, tag: TagId) -> f64 {
        self.longest_remaining(entity, |active| {
            active.attached && active.granted_tags.contains(&tag)
        })
    }

    /// The same over the tag and every tag below it.
    pub fn tag_family_duration_remaining(&self, entity: EntityId, tag: TagId) -> f64 {
        self.longest_remaining(entity, |active| {
            active.attached && self.table().any_is_a(&active.granted_tags, tag)
        })
    }

    /// The longest time left on the active effects of `definition`, those that
    /// are inhibited included: their time runs too.
    pub fn effect_duration_remaining(
        &self,
        entity: EntityId,
        definition: &Rc<EffectDefinition>,
    ) -> f64 {
        self.longest_remaining(entity, |active| {
            Rc::ptr_eq(&active.spec.definition, definition)
        })
    }

    pub fn tag_turns_remaining(&self, entity: EntityId, tag: TagId) -> u32 {
        let Some(held) = self.entity(entity) else {
            return 0;
        };
        held.effects
            .iter()
            .filter(|active| active.attached && active.granted_tags.contains(&tag))
            .filter(|active| active.policy() == DurationPolicy::TurnBased)
            .map(|active| active.turns_remaining)
            .fold(0, u32::max)
    }

    /// Remove an effect whose time the game ends early.
    pub(super) fn end(&mut self, entity: EntityId, handle: EffectHandle) -> bool {
        self.remove(entity, handle, RemovalReason::Explicit)
    }
}
