//! Abilities that hold, block and cancel by tag.

use super::{ActivationError, CancelReason, grant::Grant};
use crate::effects::Component;
use crate::identity::{AbilityHandle, ActivationId, EntityId};
use crate::tags::{TagId, TagQuery, TagTable};
use crate::world::{World, entity::Entity};

/// Whether the tags of a grant answer `query`.
fn carries(table: &TagTable, grant: &Grant, query: &TagQuery) -> bool {
    query.holds_with(|tag| {
        table.any_is_a(&grant.definition.ability_tags, tag)
            || table.any_is_a(&grant.dynamic_tags, tag)
    })
}

impl World {
    pub(crate) fn carries(&self, handle: AbilityHandle, query: &TagQuery) -> bool {
        self.grant_ref(handle)
            .is_some_and(|grant| carries(&self.table, grant, query))
    }

    /// Hold or let go of the tags an ability owns while it runs.
    pub(crate) fn change_owned_tags(&mut self, entity: EntityId, tags: &[TagId], add: bool) {
        if tags.is_empty() {
            return;
        }
        let mut receipts = self.receipts();
        for &tag in tags {
            self.change_tag(entity, tag, add, &mut receipts);
        }
        self.publish_tags(entity, receipts);
    }

    /// Whether something blocks `grant`: another ability that is running,
    /// an effect, or a row of the relationship table.
    fn blocked_by_active(&self, held: &Entity, grant: &Grant) -> bool {
        let blocked = |query: &TagQuery| !query.is_empty() && carries(&self.table, grant, query);
        let rows = &held.abilities.relationships;
        let by_ability = held
            .abilities
            .grants
            .iter()
            .filter(|other| other.active > 0 && other.handle != grant.handle)
            .any(|other| {
                blocked(&other.definition.block_abilities)
                    || rows.iter().any(|row| {
                        blocked(&row.blocks)
                            && !row.ability.is_empty()
                            && carries(&self.table, other, &row.ability)
                    })
            });
        by_ability
            || held
                .effects
                .iter()
                .filter(|active| !active.inhibited())
                .flat_map(|active| &active.spec().definition.components)
                .any(|component| {
                    matches!(component, Component::BlockAbilities(query) if blocked(query))
                })
    }

    /// What the tags of the owner and of its other abilities say.
    pub(crate) fn tags_permit(&self, handle: AbilityHandle) -> Result<(), ActivationError> {
        let held = self
            .entity(handle.entity())
            .ok_or(ActivationError::NotFound)?;
        let grant = held
            .abilities
            .grant(handle)
            .ok_or(ActivationError::NotFound)?;
        let definition = &grant.definition;
        if definition.activation_blocked.matches_configured(&held.tags) {
            return Err(ActivationError::BlockedTag);
        }
        let required = &definition.activation_required;
        if !required.is_empty() && !required.matches(&held.tags) {
            return Err(ActivationError::MissingTag);
        }
        if self.blocked_by_active(held, grant) {
            return Err(ActivationError::BlockedByActiveAbility);
        }
        for row in held.abilities.relationships.iter() {
            if row.ability.is_empty() || !carries(&self.table, grant, &row.ability) {
                continue;
            }
            if row.blocked_by.matches_configured(&held.tags) {
                return Err(ActivationError::BlockedTag);
            }
            if !row.requires.is_empty() && !row.requires.matches(&held.tags) {
                return Err(ActivationError::MissingTag);
            }
        }
        Ok(())
    }

    /// Cancel what the ability that just started does not live with.
    pub(crate) fn cancel_conflicting(&mut self, handle: AbilityHandle) {
        let entity = handle.entity();
        let Some(grant) = self.grant_ref(handle) else {
            return;
        };
        let definition = std::rc::Rc::clone(&grant.definition);
        let excluding = (!definition.allow_self_cancel).then_some(handle);
        self.cancel_abilities_matching(entity, &definition.cancel_abilities, excluding);
        let Some(rows) = self
            .entity(entity)
            .map(|held| std::rc::Rc::clone(&held.abilities.relationships))
        else {
            return;
        };
        for row in rows.iter() {
            if !row.ability.is_empty() && self.carries(handle, &row.ability) {
                self.cancel_abilities_matching(entity, &row.cancels, excluding);
            }
        }
    }

    /// Cancel the runs of every ability `query` picks that can be cancelled.
    pub fn cancel_abilities_matching(
        &mut self,
        entity: EntityId,
        query: &TagQuery,
        excluding: Option<AbilityHandle>,
    ) {
        if query.is_empty() {
            return;
        }
        let granted = self.granted_list(entity);
        for &handle in &granted {
            if Some(handle) != excluding && self.carries(handle, query) {
                self.cancel_runs(handle);
            }
        }
        self.recycle_abilities(granted);
    }

    /// Cancel the runs of every ability that carries one of `tags`. Whether
    /// any was.
    pub fn cancel_abilities_with_tags(&mut self, entity: EntityId, tags: &[TagId]) -> bool {
        let granted = self.granted_list(entity);
        let mut any = false;
        for &handle in &granted {
            let picked = self.grant_ref(handle).is_some_and(|grant| {
                tags.iter().any(|&tag| {
                    self.table.any_is_a(&grant.definition.ability_tags, tag)
                        || self.table.any_is_a(&grant.dynamic_tags, tag)
                })
            });
            if picked {
                any |= self.cancel_runs(handle);
            }
        }
        self.recycle_abilities(granted);
        any
    }

    fn cancel_runs(&mut self, handle: AbilityHandle) -> bool {
        self.cancel_cancellable(handle, CancelReason::CancelledByTag)
    }

    /// Cancel the runs of one grant that can be cancelled, as something outside
    /// the ability asks. Whether any was.
    pub fn cancel_ability(&mut self, handle: AbilityHandle) -> bool {
        self.cancel_cancellable(handle, CancelReason::Manual)
    }

    /// Cancel one run if it can be cancelled, as whoever started it asks.
    /// Whether it was.
    pub fn cancel_run(&mut self, handle: AbilityHandle, activation: ActivationId) -> bool {
        self.is_cancellable(handle, activation)
            && self.finish(handle, activation, true, CancelReason::Manual)
    }

    /// Cancel what runs of every grant of `definition` the entity holds, as the
    /// original's `CancelAbility` does by class. Whether any run was.
    pub fn cancel_ability_definition(
        &mut self,
        entity: EntityId,
        definition: &std::rc::Rc<super::AbilityDefinition>,
    ) -> bool {
        let granted = self.granted_list(entity);
        let mut any = false;
        for &handle in &granted {
            let named = self
                .grant_ref(handle)
                .is_some_and(|grant| std::rc::Rc::ptr_eq(&grant.definition, definition));
            if named {
                any |= self.cancel_ability(handle);
            }
        }
        self.recycle_abilities(granted);
        any
    }

    fn cancel_cancellable(&mut self, handle: AbilityHandle, reason: CancelReason) -> bool {
        let runs = self.runs_of(handle);
        let mut any = false;
        for &activation in &runs {
            if self.is_cancellable(handle, activation) {
                any |= self.finish(handle, activation, true, reason);
            }
        }
        self.recycle_runs(runs);
        any
    }

    /// Refuse, from outside, the abilities `query` picks. Each block has to
    /// be lifted once.
    pub fn block_abilities(&mut self, entity: EntityId, query: &TagQuery) {
        if query.is_empty() {
            return;
        }
        let Some(held) = self.entity_mut(entity) else {
            return;
        };
        let blocks = &mut held.abilities.blocks;
        match blocks.iter_mut().find(|entry| entry.0 == *query) {
            Some(entry) => entry.1 = entry.1.saturating_add(1),
            None => blocks.push((query.clone(), 1)),
        }
        self.request_reevaluation(entity);
    }

    pub fn unblock_abilities(&mut self, entity: EntityId, query: &TagQuery) {
        let Some(held) = self.entity_mut(entity) else {
            return;
        };
        for entry in &mut held.abilities.blocks {
            if entry.0 == *query {
                entry.1 = entry.1.saturating_sub(1);
            }
        }
        held.abilities.blocks.retain(|entry| entry.1 > 0);
        self.request_reevaluation(entity);
    }

    pub fn is_ability_blocked(&self, handle: AbilityHandle) -> bool {
        self.entity(handle.entity()).is_some_and(|held| {
            held.abilities.grant(handle).is_some_and(|grant| {
                held.abilities
                    .blocks
                    .iter()
                    .any(|entry| carries(&self.table, grant, &entry.0))
            })
        })
    }

    /// Whether the tags of `target` suit the ability.
    pub fn accepts_target(&self, handle: AbilityHandle, target: EntityId) -> bool {
        let (Some(grant), Some(held)) = (self.grant_ref(handle), self.entity(target)) else {
            return false;
        };
        let definition = &grant.definition;
        !definition.target_blocked.matches_configured(&held.tags)
            && definition.target_required.matches(&held.tags)
    }
}
