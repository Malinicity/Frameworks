//! Which waits what happened answers: notices, inputs, decisions and events.

use super::tasks::{Kind, Waiting};
use super::{CancelReason, CommitStatus, Comparison, Direction, Payload, Removal, Wait, Which};
use crate::effects::{ApplicationStatus, EffectQuery, EffectSpec, Subject};

use crate::identity::{AbilityHandle, EntityId, TaskId};
use crate::signals::EventData;
use crate::tags::{Match, TagId, TagNotice};
use crate::values::{is_equal_approx, is_zero_approx};
use crate::world::{Notice, World, lend};
use std::rc::Rc;

/// What an answered wait saw, and whether that ends it.
pub(super) type Hit = (Payload, bool);

fn compare(comparison: Comparison, value: f64, threshold: f64) -> bool {
    match comparison {
        Comparison::Less => value < threshold,
        Comparison::LessOrEqual => value <= threshold,
        Comparison::Greater => value > threshold,
        Comparison::GreaterOrEqual => value >= threshold,
        Comparison::Equal => is_equal_approx(value, threshold),
    }
}

pub(super) fn once(payload: Payload) -> Option<Hit> {
    Some((payload, true))
}

impl World {
    fn answer(&mut self, id: TaskId, hit: Option<Hit>) {
        match hit {
            Some((payload, true)) => self.succeed_task(id, payload),
            Some((payload, false)) => self.report_task(id, payload),
            None => {}
        }
    }

    /// Whether a wait holds already when it starts.
    pub(crate) fn ask_at_start(&mut self, id: TaskId) {
        let Some(task) = self.task(id) else {
            return;
        };
        let owner = task.handle.entity();
        let Kind::Wait { wait, .. } = &task.kind else {
            return;
        };
        let hit = match wait {
            Wait::Repeat { interval, .. } => {
                if !(interval.is_finite() && *interval > 0.0) {
                    self.cancel_task(id, CancelReason::Manual, true);
                }
                return;
            }
            Wait::Until { condition, .. } => {
                let condition = Rc::clone(condition);
                condition(self, owner).then_some((Payload::None, true))
            }
            Wait::TagQuery { on, .. } => {
                let watched = match on {
                    Some(on) => *on,
                    None => owner,
                };
                self.tag_query_holds(wait, watched)
            }
            Wait::AttributeThreshold {
                attribute,
                comparison,
                value,
                immediately: true,
            } => self
                .attributes(owner)
                .and_then(|held| held.current(*attribute))
                .filter(|&now| compare(*comparison, now, *value))
                .map(|now| (Payload::Value(now), true)),
            Wait::AttributeRatio { .. } => self.ratio_crossed(wait, owner),
            _ => None,
        };
        self.answer(id, hit);
    }

    fn tag_query_holds(&self, wait: &Wait, watched: EntityId) -> Option<Hit> {
        let Wait::TagQuery { query, desired, .. } = wait else {
            return None;
        };
        let held = self.tags(watched)?;
        (query.matches(held) == *desired).then_some((Payload::None, true))
    }

    fn ratio_crossed(&self, wait: &Wait, watched: EntityId) -> Option<Hit> {
        let Wait::AttributeRatio {
            of,
            over,
            direction,
            ratio,
        } = wait
        else {
            return None;
        };
        let held = self.attributes(watched)?;
        let (part, whole) = (held.current(*of)?, held.current(*over)?);
        if is_zero_approx(whole) {
            return None;
        }
        let now = part / whole;
        let crossed = match direction {
            Direction::AtOrBelow => now <= *ratio,
            Direction::AtOrAbove => now >= *ratio,
        };
        crossed.then_some((Payload::Value(now), true))
    }

    /// Show a notice of `entity` to the tasks watching it.
    pub(crate) fn tell_watchers(&mut self, entity: EntityId, notice: &Notice) {
        let mut list = lend(&mut self.scratch.tasks);
        if let Some(held) = self.entity(entity) {
            list.extend(&held.abilities.watchers);
        }
        // What the effect of a notice grants, gathered once for every query that asks.
        let mut granted = lend(&mut self.scratch.tags);
        if let Notice::AppliedToTarget { spec, .. }
        | Notice::Received { spec, .. }
        | Notice::EffectExecuted { spec, .. }
        | Notice::EffectRemoved { spec, .. } = notice
        {
            granted.extend(spec.definition.granted_tags());
        }
        for &id in &list {
            let hit = self
                .task(id)
                .and_then(|task| self.sees(task, entity, (notice, &granted)));
            self.answer(id, hit);
        }
        list.clear();
        self.scratch.tasks.push(list);
        granted.clear();
        self.scratch.tags.push(granted);
    }

    fn sees(
        &self,
        task: &Waiting,
        watched: EntityId,
        (notice, granted): (&Notice, &[TagId]),
    ) -> Option<Hit> {
        let Kind::Wait { wait, .. } = &task.kind else {
            return None;
        };
        match notice {
            Notice::Tag(change) => self.sees_tag(wait, watched, *change),
            Notice::AttributeChanged {
                attribute,
                old,
                new,
                spec,
            } => match wait {
                Wait::Attribute {
                    attribute: wanted, ..
                } if wanted == attribute => once(Payload::Attribute {
                    old: *old,
                    new: *new,
                    spec: spec.clone(),
                }),
                Wait::AttributeThreshold {
                    attribute: wanted,
                    comparison,
                    value,
                    ..
                } if wanted == attribute && compare(*comparison, *new, *value) => {
                    once(Payload::Value(*new))
                }
                Wait::AttributeRatio { of, over, .. } if of == attribute || over == attribute => {
                    self.ratio_crossed(wait, watched)
                }
                _ => None,
            },
            Notice::GameplayEvent(event) => self.sees_event(wait, event),
            Notice::AbilityActivated { handle, .. } => match wait {
                Wait::Activated { which, .. } if self.is_watched(which, *handle) => {
                    once(Payload::Ability(*handle))
                }
                _ => None,
            },
            Notice::AbilityEnded {
                handle,
                cancelled,
                reason,
                ..
            } => match wait {
                Wait::Ended { which, .. } if self.is_watched(which, *handle) => {
                    once(Payload::AbilityEnded {
                        handle: *handle,
                        cancelled: *cancelled,
                        reason: *reason,
                    })
                }
                _ => None,
            },
            Notice::AbilityCommitted { handle, result, .. } => match wait {
                Wait::Committed { handle: wanted, .. }
                    if wanted.is_none_or(|wanted| wanted == *handle)
                        && result.status == CommitStatus::Success =>
                {
                    once(Payload::Commit(Rc::clone(result)))
                }
                _ => None,
            },
            _ => self.sees_effect(wait, watched, (notice, granted)),
        }
    }

    fn sees_tag(&self, wait: &Wait, watched: EntityId, change: TagNotice) -> Option<Hit> {
        match (wait, change) {
            (Wait::TagAdded { tag, .. }, TagNotice::Added(added))
                if self.table.is_a(added, *tag) =>
            {
                once(Payload::Tag(added))
            }
            (Wait::TagRemoved { tag, .. }, TagNotice::Removed(removed))
                if self.table.is_a(removed, *tag) && !self.holds(watched, *tag) =>
            {
                once(Payload::Tag(removed))
            }
            (Wait::TagCount { tag, .. }, TagNotice::FamilyCountChanged(member, count))
                if member == *tag =>
            {
                once(Payload::Count(count))
            }
            (
                Wait::TagQuery { .. },
                TagNotice::Added(_) | TagNotice::Removed(_) | TagNotice::CountChanged(..),
            ) => self.tag_query_holds(wait, watched),
            _ => None,
        }
    }

    fn holds(&self, entity: EntityId, tag: TagId) -> bool {
        self.tags(entity)
            .is_some_and(|held| held.has(tag, Match::Hierarchical))
    }

    fn sees_event(&self, wait: &Wait, event: &Rc<EventData>) -> Option<Hit> {
        let Wait::Event {
            tag,
            once: ends,
            exact,
            ..
        } = wait
        else {
            return None;
        };
        let matched = if *exact {
            event.tag == *tag
        } else {
            self.table.is_a(event.tag, *tag)
        };
        matched.then(|| (Payload::Event(Rc::clone(event)), *ends))
    }

    fn is_watched(&self, which: &Which, handle: AbilityHandle) -> bool {
        match which {
            Which::One(wanted) => *wanted == handle,
            Which::Tagged(query) => self.carries(handle, query),
        }
    }

    fn picks(
        &self,
        query: &EffectQuery,
        (spec, granted): (&EffectSpec, &[TagId]),
        target: EntityId,
    ) -> bool {
        let Some(held) = self.tags(target) else {
            return false;
        };
        let subject = Subject {
            spec,
            granted,
            inhibited: None,
        };
        query.matches(&self.table, &subject, held)
    }

    fn wanted(
        &self,
        query: &Option<Rc<EffectQuery>>,
        applied: (&EffectSpec, &[TagId]),
        target: EntityId,
    ) -> bool {
        query
            .as_ref()
            .is_none_or(|query| self.picks(query, applied, target))
    }

    fn sees_effect(
        &self,
        wait: &Wait,
        watched: EntityId,
        (notice, granted): (&Notice, &[TagId]),
    ) -> Option<Hit> {
        match (wait, notice) {
            (Wait::EffectAppliedToTarget { query }, Notice::AppliedToTarget { target, spec })
                if self.wanted(query, (spec, granted), *target) =>
            {
                once(Payload::AppliedToTarget {
                    target: *target,
                    spec: Rc::clone(spec),
                })
            }
            (Wait::EffectBlockedByImmunity { .. }, Notice::ApplicationFinished(result))
                if result.status == ApplicationStatus::Immune =>
            {
                once(Payload::Immune)
            }
            (
                Wait::EffectApplied {
                    query, once: ends, ..
                },
                Notice::Received { spec, .. },
            ) if self.wanted(query, (spec, granted), watched) => {
                Some((Payload::Effect(Rc::clone(spec)), *ends))
            }
            (
                Wait::EffectApplied {
                    query,
                    once: ends,
                    periodic: true,
                    ..
                },
                Notice::EffectExecuted { spec, .. },
            ) if self.wanted(query, (spec, granted), watched) => {
                Some((Payload::Effect(Rc::clone(spec)), *ends))
            }
            (
                Wait::EffectRemoved { which, .. },
                Notice::EffectRemoved {
                    handle,
                    reason,
                    spec,
                    ..
                },
            ) if match which {
                Removal::One(wanted) => wanted == handle,
                Removal::Matching(query) => self.picks(query, (spec, granted), watched),
            } =>
            {
                once(Payload::EffectRemoved {
                    handle: *handle,
                    reason: *reason,
                })
            }
            (
                Wait::StackChanged { effect },
                Notice::StackChanged {
                    handle,
                    before,
                    after,
                },
            ) if effect == handle => once(Payload::Stacks {
                before: *before,
                after: *after,
            }),
            _ => None,
        }
    }

    /// Show each task of `entity` that `hit` answers.
    pub(super) fn tell_tasks(
        &mut self,
        entity: EntityId,
        hit: impl Fn(&Self, &Waiting) -> Option<Hit>,
    ) {
        if self
            .entity(entity)
            .is_none_or(|held| held.abilities.tasks.is_empty())
        {
            return;
        }
        let mut list = lend(&mut self.scratch.tasks);
        if let Some(held) = self.entity(entity) {
            list.extend(held.abilities.tasks.iter().map(|task| task.id));
        }
        for &id in &list {
            let seen = self.task(id).and_then(|task| hit(self, task));
            self.answer(id, seen);
        }
        list.clear();
        self.scratch.tasks.push(list);
    }

    pub(crate) fn tell_decision(&mut self, entity: EntityId, confirmed: bool) {
        self.tell_tasks(entity, |_, task| match &task.kind {
            Kind::Wait {
                wait: Wait::ConfirmCancel { .. },
                ..
            } => once(Payload::Confirmed(confirmed)),
            _ => None,
        });
    }

    /// An event for the tasks of the entity it is sent to. Those of other
    /// entities watch it.
    pub(crate) fn tell_local_event(&mut self, entity: EntityId, event: &Rc<EventData>) {
        self.tell_tasks(entity, |world, task| match &task.kind {
            Kind::Wait { wait, .. } => match wait {
                Wait::Event { from, .. } if from.is_none_or(|from| from == entity) => {
                    world.sees_event(wait, event)
                }
                _ => None,
            },
            _ => None,
        });
    }
}
