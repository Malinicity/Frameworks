//! Giving abilities, taking them back and asking what an entity holds.

use super::grant::{Grant, Instance};
use super::{
    Ability, AbilityCx, AbilityDefinition, AbilityReading, ActivationContext, ActivationError,
    CancelReason, GrantError, GrantOptions, GrantSource, RemovalPolicy, TagRelationship,
};
use crate::identity::{AbilityHandle, ActivationId, DefinitionId, EffectHandle, EntityId};
use crate::tags::{TagId, TagQuery};
use crate::world::{Notice, Stale, World, lend};
use std::rc::Rc;

impl World {
    /// Make an ability known by its id, for effects that grant it.
    pub fn define_ability(&mut self, definition: Rc<AbilityDefinition>) {
        if definition.id.is_some() {
            self.ability_definitions
                .retain(|held| held.id != definition.id);
        }
        self.ability_definitions.push(definition);
    }

    pub(crate) fn ability_definition(&self, id: DefinitionId) -> Option<Rc<AbilityDefinition>> {
        self.ability_definitions
            .iter()
            .find(|held| held.id == Some(id))
            .map(Rc::clone)
    }

    /// Build the instances a grant of `definition` needs, in the list of one that left.
    pub(crate) fn build_instances(
        &mut self,
        definition: &Rc<AbilityDefinition>,
    ) -> Result<Vec<Instance>, GrantError> {
        if !definition.is_legal() {
            return Err(GrantError::Invalid);
        }
        let wanted = if definition.is_per_actor() {
            1
        } else {
            usize::from(self.limits.instances)
        };
        let mut built = lend(&mut self.scratch.instances);
        built.reserve_exact(wanted);
        for _ in 0..wanted {
            built.push(Instance::new(self.shared_or_built(definition)?));
        }
        Ok(built)
    }

    /// An instance for a grant of `definition`: the one all its grants share when the
    /// ability keeps nothing, else a new one.
    fn shared_or_built(
        &mut self,
        definition: &Rc<AbilityDefinition>,
    ) -> Result<Rc<dyn Ability>, GrantError> {
        let held = self.stateless.iter();
        let shared = held
            .into_iter()
            .find(|(of, _)| std::ptr::eq(of.as_ptr(), Rc::as_ptr(definition)));
        if let Some((_, ability)) = shared {
            return Ok(Rc::clone(ability));
        }
        let made = (definition.factory)().ok_or(GrantError::Instantiation)?;
        let made: Rc<dyn Ability> = Rc::from(made);
        if made.is_stateless() {
            // A definition nobody holds any more is granted no more.
            self.stateless.retain(|(of, _)| of.strong_count() > 0);
            let of = Rc::downgrade(definition);
            self.stateless.push((of, Rc::clone(&made)));
        }
        Ok(made)
    }

    pub fn grant(
        &mut self,
        entity: EntityId,
        definition: &Rc<AbilityDefinition>,
        options: GrantOptions,
    ) -> Result<AbilityHandle, GrantError> {
        let held = self.accepting(entity).ok_or(GrantError::Stale)?;
        if held.suppress_grants {
            return Err(GrantError::Suppressed);
        }
        if held.abilities.grants.len() >= usize::from(self.limits.abilities) {
            return Err(GrantError::Capacity);
        }
        let instances = self.build_instances(definition)?;
        self.commit_grant(entity, Rc::clone(definition), instances, options)
    }

    pub(crate) fn commit_grant(
        &mut self,
        entity: EntityId,
        definition: Rc<AbilityDefinition>,
        instances: Vec<Instance>,
        options: GrantOptions,
    ) -> Result<AbilityHandle, GrantError> {
        let limit = usize::from(self.limits.abilities);
        // Granting is the cold boundary where the room for its prices and receipts is made.
        let cooldowns = definition.cooldown_effect.is_some() as usize
            + definition.shared_cooldown_effects.len();
        self.answers
            .reserve(&self.limits, definition.costs.len(), cooldowns);
        self.answers
            .reserve_settled(&self.limits, definition.custom_costs.len());
        let held = self.entity_mut(entity).ok_or(GrantError::Stale)?;
        if held.abilities.taken() >= limit {
            return Err(GrantError::Capacity);
        }
        let handle = held.handles.ability().ok_or(GrantError::Stale)?;
        let input_action = options
            .input_action
            .or_else(|| definition.input_action.clone());
        let per_actor = definition.is_per_actor();
        held.abilities.grants.push(Grant {
            handle,
            definition,
            level: options.level,
            input_id: options.input_id,
            input_action,
            source: options.source,
            dynamic_tags: options.dynamic_tags,
            instances,
            active: 0,
            pending_remove: false,
            retiring: false,
            attempted: false,
            restored_start: false,
            last_answer: None,
        });
        self.reserve_cooldowns(entity);
        if per_actor {
            self.call_instance(handle, 0, |ability, cx| ability.granted(cx));
        }
        self.granted_policy(handle);
        self.emit(entity, Notice::AbilityGranted(handle));
        Ok(handle)
    }

    /// A place for every cooldown the grants of `entity` start, and the world's spares.
    fn reserve_cooldowns(&mut self, entity: EntityId) {
        let tags = self.limits.tags as usize;
        let blank = Rc::clone(&self.answers.blank);
        let Some(held) = self.entity_mut(entity) else {
            return;
        };
        let grants = &held.abilities.grants;
        let cooldowns = || grants.iter().flat_map(|grant| grant.definition.cooldowns());
        let wanted = cooldowns().count();
        if wanted == 0 {
            return;
        }
        let most = cooldowns()
            .map(|effect| effect.granted_tags().count())
            .fold(0, usize::max);
        let mut made = held.abilities.cooldown_room.reserve(wanted, &blank, tags);
        made += self.answers.reserve_spare_cooldowns(&self.limits);
        // Each effect that holds keeps the list of the tags it granted.
        self.scratch
            .granted
            .extend(std::iter::repeat_with(|| Vec::with_capacity(most)).take(made));
    }

    /// Grant, activate and take away once nothing of it runs.
    pub fn give_and_activate_once(
        &mut self,
        entity: EntityId,
        definition: &Rc<AbilityDefinition>,
        options: GrantOptions,
    ) -> Result<ActivationId, ActivationError> {
        let handle = self
            .grant(entity, definition, options)
            .map_err(|_| ActivationError::InternalError)?;
        let result = self.try_activate(handle, ActivationContext::default());
        let policy = if result.is_ok() {
            RemovalPolicy::AfterActiveEnd
        } else {
            RemovalPolicy::CancelImmediately
        };
        // An ability that took itself away is already where this would leave it.
        let _gone = self.remove_ability(handle, policy);
        result
    }

    pub fn remove_ability(
        &mut self,
        handle: AbilityHandle,
        policy: RemovalPolicy,
    ) -> Result<(), Stale> {
        let grant = self.grant_mut(handle).ok_or(Stale)?;
        if policy == RemovalPolicy::AfterActiveEnd && grant.active > 0 {
            grant.pending_remove = true;
        } else {
            self.retire(handle, true);
        }
        Ok(())
    }

    /// Cancel what the ability runs and forget it.
    pub(crate) fn retire(&mut self, handle: AbilityHandle, reevaluate: bool) {
        let Some(grant) = self.grant_mut(handle) else {
            return;
        };
        if grant.retiring {
            return;
        }
        grant.retiring = true;
        grant.pending_remove = true;
        if grant.definition.is_per_actor() {
            self.call_instance(handle, 0, |ability, cx| ability.removed(cx));
        }
        self.abort_runs(handle, CancelReason::Removed);
        // What was started outside any run stops too.
        self.cancel_instance_tasks(handle, None, CancelReason::Removed);
        self.end_run_cues(handle, None);
        let entity = handle.entity();
        if let Some(held) = self.entity_mut(entity) {
            held.abilities
                .wakes
                .retain(|pending| pending.handle != handle);
        }
        self.drop_grant(handle);
        if reevaluate {
            self.request_reevaluation(entity);
        }
    }

    /// Forget a grant, keeping the room of its instances.
    fn drop_grant(&mut self, handle: AbilityHandle) {
        let Some(held) = self.entity_mut(handle.entity()) else {
            return;
        };
        let grants = &mut held.abilities.grants;
        let Some(at) = grants.iter().position(|grant| grant.handle == handle) else {
            return;
        };
        let mut instances = grants.remove(at).instances;
        instances.clear();
        self.scratch.instances.push(instances);
    }

    pub fn clear_abilities(&mut self, entity: EntityId) {
        let Some(held) = self.entity_mut(entity) else {
            return;
        };
        held.abilities.generation += 1;
        held.abilities.suspended += 1;
        let granted = self.granted_list(entity);
        for &handle in &granted {
            self.retire(handle, false);
        }
        self.recycle_abilities(granted);
        if let Some(held) = self.entity_mut(entity) {
            held.abilities.grants.clear();
            held.abilities.held.clear();
            // No run a restore put back is left to be lenient with.
            held.abilities.unjudged = false;
            held.abilities.suspended -= 1;
        }
    }

    /// The grants of `entity` as they stand, to walk while they change.
    pub(crate) fn granted_list(&mut self, entity: EntityId) -> Vec<AbilityHandle> {
        let mut list = lend(&mut self.scratch.abilities);
        if let Some(held) = self.entity(entity) {
            list.extend(held.abilities.grants.iter().map(|grant| grant.handle));
        }
        list
    }

    pub(crate) fn recycle_abilities(&mut self, mut list: Vec<AbilityHandle>) {
        list.clear();
        self.scratch.abilities.push(list);
    }

    pub(crate) fn grant_ref(&self, handle: AbilityHandle) -> Option<&Grant> {
        self.entity(handle.entity())?.abilities.grant(handle)
    }

    pub(crate) fn grant_mut(&mut self, handle: AbilityHandle) -> Option<&mut Grant> {
        self.entity_mut(handle.entity())?
            .abilities
            .grant_mut(handle)
    }

    /// Call into one instance, then tell it what woke it meanwhile.
    pub(crate) fn call_instance(
        &mut self,
        handle: AbilityHandle,
        index: usize,
        call: impl FnOnce(&dyn super::Ability, &mut AbilityCx<'_>),
    ) {
        self.invoke_instance(handle, index, call);
        self.flush_wakes(handle, index);
    }

    fn count_call(&mut self, handle: AbilityHandle, index: usize, entering: bool) {
        if let Some(instance) = self
            .grant_mut(handle)
            .and_then(|grant| grant.instances.get_mut(index))
        {
            instance.calls = if entering {
                instance.calls.saturating_add(1)
            } else {
                instance.calls.saturating_sub(1)
            };
        }
    }

    /// Call into one instance with what it needs to act on the world.
    pub(crate) fn invoke_instance(
        &mut self,
        handle: AbilityHandle,
        index: usize,
        call: impl FnOnce(&dyn super::Ability, &mut AbilityCx<'_>),
    ) {
        let Some(grant) = self.grant_ref(handle) else {
            return;
        };
        let level = grant.level;
        let Some(instance) = grant.instances.get(index) else {
            return;
        };
        let ability = Rc::clone(&instance.ability);
        let (activation, context) = match &instance.run {
            Some(run) => (Some(run.id), run.context.clone()),
            None => (None, ActivationContext::default()),
        };
        self.count_call(handle, index, true);
        let mut cx = AbilityCx {
            world: self,
            handle,
            activation,
            level,
            context,
            instance: Rc::clone(&ability),
        };
        call(ability.as_ref(), &mut cx);
        self.count_call(handle, index, false);
    }

    pub fn ability(&self, handle: AbilityHandle) -> Option<AbilityReading<'_>> {
        self.grant_ref(handle).map(Grant::reading)
    }

    /// The first live grant of `definition` the entity holds: what naming an ability means,
    /// as "by class" does in the original.
    pub fn first_grant(
        &self,
        owner: EntityId,
        definition: &Rc<AbilityDefinition>,
    ) -> Option<AbilityHandle> {
        self.abilities(owner).find(|&handle| {
            self.ability(handle).is_some_and(|grant| {
                !grant.pending_remove && Rc::ptr_eq(grant.definition, definition)
            })
        })
    }

    pub fn abilities(&self, entity: EntityId) -> impl Iterator<Item = AbilityHandle> + '_ {
        self.entity(entity)
            .into_iter()
            .flat_map(|held| held.abilities.grants.iter().map(|grant| grant.handle))
    }

    /// The abilities whose tags `query` picks.
    pub fn find_abilities<'a>(
        &'a self,
        entity: EntityId,
        query: &'a TagQuery,
    ) -> impl Iterator<Item = AbilityHandle> + 'a {
        self.abilities(entity)
            .filter(move |handle| !query.is_empty() && self.carries(*handle, query))
    }

    pub fn abilities_for_input(
        &self,
        entity: EntityId,
        input: u32,
    ) -> impl Iterator<Item = AbilityHandle> + '_ {
        self.abilities(entity).filter(move |handle| {
            self.grant_ref(*handle)
                .is_some_and(|grant| grant.input_id == Some(input))
        })
    }

    pub fn effect_that_granted(&self, handle: AbilityHandle) -> Option<EffectHandle> {
        match self.grant_ref(handle)?.source {
            Some(GrantSource::Effect(effect)) => Some(effect),
            _ => None,
        }
    }

    pub fn set_dynamic_ability_tags(
        &mut self,
        handle: AbilityHandle,
        tags: Vec<TagId>,
    ) -> Result<(), Stale> {
        self.grant_mut(handle).ok_or(Stale)?.dynamic_tags = tags;
        Ok(())
    }

    pub fn set_tag_relationships(
        &mut self,
        entity: EntityId,
        relationships: Rc<[TagRelationship]>,
    ) -> Result<(), Stale> {
        self.entity_mut(entity)
            .ok_or(Stale)?
            .abilities
            .relationships = relationships;
        Ok(())
    }
}
