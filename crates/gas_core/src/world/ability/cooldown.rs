//! Cooldowns are tags an effect grants for a while; this reads them, shortens them and
//! clears them.

use super::{AbilityDefinition, CommitStatus};
use crate::effects::{ActiveEffect, DurationPolicy, EffectDefinition, RemovalReason};
use crate::identity::{AbilityHandle, EffectHandle, EntityId};
use crate::tags::TagId;
use crate::world::World;
use std::rc::Rc;

/// Where the cooldown of one ability stands. `Tags` is `()` in what is read every frame,
/// which lists no tags and so takes no memory.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CooldownState<Tags = Vec<TagId>> {
    pub active: bool,
    pub infinite: bool,
    pub seconds_remaining: f64,
    pub turns_remaining: u32,
    /// The longest duration and turn count of the effects that are running.
    pub duration: f64,
    pub turns: u32,
    pub tags: Tags,
}

/// How much to take from the time a cooldown has left, in the unit its effect counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CooldownCut {
    Seconds(f64),
    Turns(u32),
}

impl CooldownCut {
    fn takes_something(self) -> bool {
        match self {
            Self::Seconds(seconds) => seconds.is_finite() && seconds > 0.0,
            Self::Turns(turns) => turns > 0,
        }
    }
}

impl AbilityDefinition {
    /// The tags any of which hold the ability back.
    pub fn cooldown_tags(&self) -> impl Iterator<Item = TagId> + '_ {
        self.cooldown_effect
            .iter()
            .chain(&self.shared_cooldown_effects)
            .flat_map(|effect| effect.granted_tags())
            .chain(self.shared_cooldown_tags.iter().copied())
    }

    /// The effects a commit starts, one named twice counting once.
    pub(crate) fn cooldowns(&self) -> impl Iterator<Item = &Rc<EffectDefinition>> {
        self.named_cooldowns()
            .enumerate()
            .filter(|(at, effect)| {
                !self
                    .named_cooldowns()
                    .take(*at)
                    .any(|held| Rc::ptr_eq(held, effect))
            })
            .map(|(_, effect)| effect)
    }

    fn named_cooldowns(&self) -> impl Iterator<Item = &Rc<EffectDefinition>> {
        self.cooldown_effect
            .iter()
            .chain(&self.shared_cooldown_effects)
    }
}

impl World {
    /// Whether every cooldown of the ability has a place to be applied in.
    pub(super) fn has_cooldown_room(&mut self, handle: AbilityHandle) -> bool {
        if self.debug.ignore_cooldowns {
            return true;
        }
        let Some(grant) = self.grant_ref(handle) else {
            return true;
        };
        let wanted = grant.definition.cooldowns().count();
        let own = self
            .entity_mut(handle.entity())
            .map_or(wanted, |held| held.abilities.cooldown_room.free(wanted));
        own + self.answers.spare_cooldowns.free(wanted - own) == wanted
    }

    /// Apply one cooldown in the room of its owner, or else in one of the world's spares. The
    /// handle is none when the effect was refused.
    pub(super) fn start_cooldown(
        &mut self,
        entity: EntityId,
        effect: &Rc<EffectDefinition>,
        level: f64,
    ) -> Result<Option<EffectHandle>, CommitStatus> {
        let own = self
            .entity_mut(entity)
            .and_then(|held| held.abilities.cooldown_room.take());
        let owned = own.is_some();
        let mut room = own
            .or_else(|| self.answers.spare_cooldowns.take())
            .ok_or(CommitStatus::CapacityExceeded)?;
        let mut spec = self.make_spec(Some(entity), effect, level);
        spec.source_tags = Some(self.tags_in(entity, &mut room));
        let applied = self.apply_reusing(entity, spec, None, &mut room);
        if !owned {
            self.answers.spare_cooldowns.put(room);
        } else if let Some(held) = self.entity_mut(entity) {
            // An owner that left while its cooldown was applied takes its room with it.
            held.abilities.cooldown_room.put(room);
        }
        Ok(applied.handle)
    }

    pub(crate) fn gated_by_cooldown(&self, handle: AbilityHandle) -> bool {
        if self.debug.ignore_cooldowns {
            return false;
        }
        let (Some(grant), Some(tags)) = (self.grant_ref(handle), self.tags(handle.entity())) else {
            return false;
        };
        grant
            .definition
            .cooldown_tags()
            .any(|tag| tags.has_any(std::slice::from_ref(&tag)))
    }

    pub fn cooldown(&self, handle: AbilityHandle) -> CooldownState {
        let clock = self.cooldown_clock(handle);
        let mut tags = Vec::new();
        if let Some(grant) = self.grant_ref(handle) {
            for tag in grant.definition.cooldown_tags() {
                if !tags.contains(&tag) {
                    tags.push(tag);
                }
            }
        }
        CooldownState {
            active: clock.active,
            infinite: clock.infinite,
            seconds_remaining: clock.seconds_remaining,
            turns_remaining: clock.turns_remaining,
            duration: clock.duration,
            turns: clock.turns,
            tags,
        }
    }

    /// The time and turns of [`World::cooldown`] without its list of tags: nothing is
    /// allocated, so that a cooldown bar can ask every frame.
    pub fn cooldown_clock(&self, handle: AbilityHandle) -> CooldownState<()> {
        let mut state = CooldownState::<()>::default();
        let entity = handle.entity();
        let Some(grant) = self.grant_ref(handle) else {
            return state;
        };
        // A tag read twice says the same, so the tags need no listing here.
        for tag in grant.definition.cooldown_tags() {
            self.read_cooldown_tag(entity, tag, &mut state);
        }
        state.active |=
            state.infinite || state.seconds_remaining > 0.0 || state.turns_remaining > 0;
        for effect in grant.definition.cooldowns() {
            for active in self.effects(entity) {
                if Rc::ptr_eq(&active.spec().definition, effect) {
                    state.duration = state.duration.max(active.spec().duration);
                    state.turns = state.turns.max(effect.turns);
                }
            }
        }
        state
    }

    fn read_cooldown_tag(&self, entity: EntityId, tag: TagId, state: &mut CooldownState<()>) {
        let seconds = self.tag_duration_remaining(entity, tag);
        if seconds.is_infinite() {
            state.infinite = true;
        } else {
            state.seconds_remaining = state.seconds_remaining.max(seconds);
        }
        state.turns_remaining = state
            .turns_remaining
            .max(self.tag_turns_remaining(entity, tag));
        state.active |= self
            .tags(entity)
            .is_some_and(|held| held.has_any(std::slice::from_ref(&tag)));
    }

    /// Take `cut` from what is left of every effect that holds the ability back and counts
    /// in that unit. The whole duration stays, so what shows progress does not start over.
    /// An effect left with nothing ends as if its clock had. The answer is how many effects
    /// were shortened.
    pub fn reduce_cooldown(&mut self, handle: AbilityHandle, cut: CooldownCut) -> usize {
        if !cut.takes_something() {
            return 0;
        }
        let entity = handle.entity();
        let list = self.holding_back(handle);
        let mut shortened = 0;
        for index in 0..list.len() {
            // Ending an effect tells listeners, who may take others away.
            let Some(effect) = list.get(index).copied() else {
                break;
            };
            let Some(active) = self.effect_mut(effect) else {
                continue;
            };
            let over = match (active.policy(), cut) {
                (DurationPolicy::Duration, CooldownCut::Seconds(seconds)) => {
                    active.time_remaining = (active.time_remaining - seconds).max(0.0);
                    active.time_remaining <= 0.0
                }
                (DurationPolicy::TurnBased, CooldownCut::Turns(turns)) => {
                    active.turns_remaining = active.turns_remaining.saturating_sub(turns);
                    active.turns_remaining == 0
                }
                _ => continue,
            };
            shortened += 1;
            // One that still owes ticks ends at its next update, once they are paid.
            if over && !active.behind {
                self.expire(entity, effect);
            } else if matches!(cut, CooldownCut::Seconds(_)) {
                // What is announced is the seconds left, which a count of turns has none of.
                self.announce_time(effect);
            }
        }
        self.recycle(list);
        shortened
    }

    /// Remove every effect that holds the ability back, those of other abilities that
    /// share a cooldown tag included. The answer is how many effects left.
    pub fn reset_cooldown(&mut self, handle: AbilityHandle) -> usize {
        let entity = handle.entity();
        let list = self.holding_back(handle);
        let mut removed = 0;
        for index in 0..list.len() {
            if let Some(effect) = list.get(index).copied()
                && self.remove(entity, effect, RemovalReason::Explicit)
            {
                removed += 1;
            }
        }
        self.recycle(list);
        removed
    }

    /// The effects that grant a cooldown tag of the ability, in a list to recycle. One a
    /// scope holds is left to its holder.
    fn holding_back(&mut self, handle: AbilityHandle) -> Vec<EffectHandle> {
        let mut list = self.handle_list();
        let definition = self
            .grant_ref(handle)
            .map(|grant| Rc::clone(&grant.definition));
        if let (Some(definition), Some(held)) = (definition, self.entity(handle.entity())) {
            let holds = |active: &&ActiveEffect| {
                !active.scoped
                    && active.granted_tags.iter().any(|&granted| {
                        definition
                            .cooldown_tags()
                            .any(|tag| self.table.is_a(granted, tag))
                    })
            };
            list.extend(
                held.effects
                    .iter()
                    .filter(holds)
                    .filter_map(ActiveEffect::handle),
            );
        }
        list
    }
}
