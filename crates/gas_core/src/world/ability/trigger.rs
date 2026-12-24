//! Abilities the world starts: on grant, while passive, on a tag and on an
//! event.

use super::{ActivationContext, ActivationPolicy, CancelReason, TriggerSource, grant::Grant};
use crate::identity::{AbilityHandle, EntityId};
use crate::signals::EventData;
use crate::tags::TagId;
use crate::world::{Notice, World, lend};
use std::rc::Rc;

/// Triggers and passives that keep feeding each other stop here.
const MAX_PASSES: usize = 64;

impl World {
    fn has_trigger(&self, grant: &Grant, source: TriggerSource, tag: TagId) -> bool {
        grant.definition.triggers.iter().any(|trigger| {
            trigger.source == source
                && trigger
                    .query
                    .matches_tags(&self.table, std::slice::from_ref(&tag))
        })
    }

    /// What a grant sets going by being made. A restore asks it once every run is back: a grant
    /// that got one is not started a second time.
    pub(crate) fn granted_policy(&mut self, handle: AbilityHandle) {
        let entity = handle.entity();
        if self
            .entity(entity)
            .is_none_or(|held| held.abilities.restoring)
        {
            return;
        }
        let Some((policy, resumed)) = self
            .grant_ref(handle)
            .map(|grant| (grant.definition.activation_policy, grant.active > 0))
        else {
            return;
        };
        match policy {
            ActivationPolicy::OnGranted if !resumed => {
                // The refusal is announced to the listeners.
                let _refused = self.try_activate(handle, ActivationContext::default());
            }
            ActivationPolicy::Passive => self.request_reevaluation(entity),
            _ => {}
        }
        let present = self.entity(entity).is_some_and(|held| {
            held.abilities.grant(handle).is_some_and(|grant| {
                grant.definition.triggers.iter().any(|trigger| {
                    trigger.source == TriggerSource::OwnedTagPresent
                        && trigger.query.matches_configured(&held.tags)
                })
            })
        });
        if present && !resumed {
            self.wake(handle);
            self.drain(entity);
        }
    }

    /// A tag arrived: start what waits for that edge.
    pub(crate) fn tag_added_triggers(&mut self, entity: EntityId, tag: TagId) {
        let granted = self.granted_list(entity);
        for &handle in &granted {
            if self
                .grant_ref(handle)
                .is_some_and(|grant| self.has_trigger(grant, TriggerSource::OwnedTagAdded, tag))
            {
                self.wake_on_tag(handle);
            }
        }
        self.recycle_abilities(granted);
        self.drain(entity);
    }

    /// A tag became held or stopped being held.
    pub(crate) fn tag_presence_triggers(&mut self, entity: EntityId, tag: TagId, present: bool) {
        let granted = self.granted_list(entity);
        for &handle in &granted {
            let Some(grant) = self.grant_ref(handle) else {
                continue;
            };
            let levelled = self.has_trigger(grant, TriggerSource::OwnedTagPresent, tag);
            // A tag that leaves is new when it returns.
            if !present
                && (levelled || self.has_trigger(grant, TriggerSource::OwnedTagAdded, tag))
                && let Some(grant) = self.grant_mut(handle)
            {
                grant.restored_start = false;
            }
            if !levelled {
                continue;
            }
            if present {
                self.wake_on_tag(handle);
            } else {
                self.abort_runs(handle, CancelReason::CancelledByTag);
            }
        }
        self.recycle_abilities(granted);
        self.drain(entity);
    }

    /// Wake for a tag, unless a restored run already stands for what it starts.
    fn wake_on_tag(&mut self, handle: AbilityHandle) {
        if self
            .grant_ref(handle)
            .is_some_and(|grant| !grant.restored_start)
        {
            self.wake(handle);
        }
    }

    fn wake(&mut self, handle: AbilityHandle) {
        if let Some(held) = self.entity_mut(handle.entity())
            && !held.abilities.woken.contains(&handle)
        {
            held.abilities.woken.push(handle);
        }
    }

    /// Start what was woken, and what that wakes.
    fn drain(&mut self, entity: EntityId) {
        let Some(held) = self.entity_mut(entity) else {
            return;
        };
        let abilities = &held.abilities;
        if abilities.draining || abilities.restoring || abilities.suspended > 0 {
            return;
        }
        held.abilities.draining = true;
        let mut woken = lend(&mut self.scratch.abilities);
        for _ in 0..MAX_PASSES {
            let Some(held) = self.entity_mut(entity) else {
                break;
            };
            if held.abilities.woken.is_empty() {
                break;
            }
            woken.clear();
            woken.append(&mut held.abilities.woken);
            for &handle in &woken {
                // The refusal is announced to the listeners.
                let _refused = self.try_activate(handle, ActivationContext::default());
            }
        }
        self.recycle_abilities(woken);
        self.end_cycle(entity, |held| {
            held.draining = false;
            let cycling = !held.woken.is_empty();
            held.woken.clear();
            cycling
        });
    }

    /// Close a bounded loop and say so if it did not settle.
    fn end_cycle(&mut self, entity: EntityId, close: impl FnOnce(&mut super::Abilities) -> bool) {
        if self
            .entity_mut(entity)
            .is_some_and(|held| close(&mut held.abilities))
        {
            self.emit(entity, Notice::TriggerCycle);
        }
    }

    /// Whether a passive ability may be running.
    fn passive_holds(&self, handle: AbilityHandle) -> bool {
        !self.is_ability_blocked(handle) && self.tags_permit(handle).is_ok()
    }

    /// Something a passive ability depends on changed.
    pub(crate) fn request_reevaluation(&mut self, entity: EntityId) {
        let Some(held) = self.entity_mut(entity) else {
            return;
        };
        held.abilities.dirty = true;
        let abilities = &held.abilities;
        if abilities.reevaluating || abilities.restoring || abilities.suspended > 0 {
            return;
        }
        held.abilities.reevaluating = true;
        for grant in &mut held.abilities.grants {
            grant.attempted = false;
        }
        for _ in 0..MAX_PASSES {
            let Some(held) = self.entity_mut(entity) else {
                break;
            };
            if !held.abilities.dirty {
                break;
            }
            held.abilities.dirty = false;
            self.reevaluate_passives(entity);
        }
        self.end_cycle(entity, |held| {
            held.reevaluating = false;
            std::mem::take(&mut held.dirty)
        });
    }

    /// The first time step after a restore: whoever brings the tags has had its turn, so the
    /// passive runs that were put back are judged as any other.
    pub(crate) fn judge_restored(&mut self, entity: EntityId) {
        if let Some(held) = self.entity_mut(entity)
            && !held.abilities.restoring
            && std::mem::take(&mut held.abilities.unjudged)
        {
            for grant in &mut held.abilities.grants {
                grant.restored_start = false;
            }
            self.request_reevaluation(entity);
        }
    }

    fn reevaluate_passives(&mut self, entity: EntityId) {
        let unjudged = self
            .entity(entity)
            .is_some_and(|held| held.abilities.unjudged);
        let granted = self.granted_list(entity);
        for &handle in &granted {
            let Some(grant) = self.grant_ref(handle) else {
                continue;
            };
            if grant.definition.activation_policy != ActivationPolicy::Passive {
                continue;
            }
            let (running, attempted) = (grant.active > 0, grant.attempted);
            if running {
                if !unjudged && !self.passive_holds(handle) {
                    self.abort_runs(handle, CancelReason::CancelledByTag);
                }
            } else if !attempted && self.can_activate(handle).is_ok() {
                if let Some(grant) = self.grant_mut(handle) {
                    grant.attempted = true;
                }
                // The refusal is announced to the listeners.
                let _refused = self.try_activate(handle, ActivationContext::default());
            }
        }
        self.recycle_abilities(granted);
    }

    /// Tell an entity that something happened, and start what listens for it.
    pub fn send_event(&mut self, target: EntityId, mut event: EventData) -> bool {
        if self.accepting(target).is_none() {
            return false;
        }
        event.target = event.target.or(Some(target));
        if event.instigator_tags.is_none() {
            event.instigator_tags = event.instigator.and_then(|id| self.owned_tags(id));
        }
        if event.target_tags.is_none() {
            event.target_tags = event.target.and_then(|id| self.owned_tags(id));
        }
        let tag = event.tag;
        let event = Rc::new(event);
        // The tasks already waiting hear it before anything new starts.
        self.tell_local_event(target, &event);
        let Some(held) = self.accepting(target) else {
            return true;
        };
        let selected: Vec<AbilityHandle> = held
            .abilities
            .grants
            .iter()
            .filter(|grant| {
                grant.definition.activation_policy == ActivationPolicy::OnGameplayEvent
                    && self.has_trigger(grant, TriggerSource::GameplayEvent, tag)
            })
            .map(|grant| grant.handle)
            .collect();
        self.emit(target, Notice::GameplayEvent(Rc::clone(&event)));
        for handle in selected {
            let Some(grant) = self.grant_ref(handle) else {
                continue;
            };
            let mut responds = true;
            if grant.definition.is_per_actor() {
                self.call_instance(handle, 0, |ability, _| {
                    responds = ability.should_respond_to_event(&event);
                });
            }
            if responds {
                let context = ActivationContext::from_shared(Rc::clone(&event));
                // The refusal is announced to the listeners.
                let _refused = self.try_activate(handle, context);
            }
        }
        true
    }

    fn owned_tags(&self, entity: EntityId) -> Option<Vec<TagId>> {
        self.entity(entity)
            .map(|held| held.tags.tags().map(|entry| entry.0).collect())
    }
}
