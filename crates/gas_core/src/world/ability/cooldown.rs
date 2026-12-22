//! Cooldowns are tags an effect grants for a while; this reads them.

use super::{AbilityDefinition, CommitStatus};
use crate::effects::EffectDefinition;
use crate::identity::{AbilityHandle, EffectHandle, EntityId};
use crate::tags::TagId;
use crate::world::World;
use std::rc::Rc;

/// Where the cooldown of one ability stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CooldownState {
    pub active: bool,
    pub infinite: bool,
    pub seconds_remaining: f64,
    pub turns_remaining: u32,
    /// The longest duration and turn count of the effects that are running.
    pub duration: f64,
    pub turns: u32,
    pub tags: Vec<TagId>,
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
        let mut state = CooldownState::default();
        let entity = handle.entity();
        let Some(grant) = self.grant_ref(handle) else {
            return state;
        };
        for tag in grant.definition.cooldown_tags() {
            if !state.tags.contains(&tag) {
                state.tags.push(tag);
                self.read_cooldown_tag(entity, tag, &mut state);
            }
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

    fn read_cooldown_tag(&self, entity: EntityId, tag: TagId, state: &mut CooldownState) {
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
}
