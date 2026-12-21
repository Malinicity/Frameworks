//! Reading the state of an entity, finding what changed and taking it in.

use super::{Catalog, EffectState, NetState, ReplicationMode};
use crate::attributes::AttributeRef;
use crate::identity::{DefinitionId, EffectHandle, EntityId};
use crate::values::is_equal_approx;
use crate::world::World;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// How often the numbers of effects that ended are dropped.
const SWEEP_EVERY: u64 = 128;

/// The number each application travels under.
#[derive(Debug, Default)]
pub struct EffectNumbers {
    numbers: HashMap<EffectHandle, u64>,
    given: u64,
}

impl EffectNumbers {
    fn of(&mut self, world: &World, handle: EffectHandle) -> u64 {
        if let Some(number) = self.numbers.get(&handle) {
            return *number;
        }
        self.given += 1;
        if self.given.is_multiple_of(SWEEP_EVERY) {
            self.numbers
                .retain(|handle, _| world.effect(*handle).is_some());
        }
        self.numbers.insert(handle, self.given);
        self.given
    }

    /// Everything about `entity` that a peer may see.
    pub fn snapshot(
        &mut self,
        world: &World,
        catalog: &Catalog,
        entity: EntityId,
        mode: ReplicationMode,
        for_owner: bool,
    ) -> NetState {
        let mut state = NetState::snapshot();
        let Some(reading) = world.reading(entity) else {
            return state;
        };
        for (name, id) in catalog.attributes() {
            let reference = AttributeRef {
                set: None,
                attribute: id,
            };
            if let Some(held) = reading.attributes.read(reference) {
                state.attributes.push((Rc::clone(name), held.base));
                state
                    .current_attributes
                    .push((Rc::clone(name), held.current));
            }
        }
        for (tag, count) in reading.tags.tags() {
            if let Some(name) = world.table().name(tag) {
                state.tags.push((name.into(), count));
            }
        }
        for ability in world.abilities(entity).filter_map(|h| world.ability(h)) {
            if let Some(id) = ability.definition.id {
                state.abilities.push(id);
                if for_owner && ability.active_count > 0 && ability.definition.replicated {
                    state.running_abilities.push(id);
                }
            }
        }
        let detailed =
            mode == ReplicationMode::Full || (mode == ReplicationMode::Mixed && for_owner);
        for effect in reading.effects {
            for cue in effect.spec().definition.cues.iter() {
                if let Some(name) = world.table().name(cue.tag).filter(|_| !cue.local_only)
                    && !state.cues.iter().any(|held| **held == *name)
                {
                    state.cues.push(name.into());
                }
            }
            let definition = effect.spec().definition.id;
            if let (true, Some(definition), Some(handle)) = (detailed, definition, effect.handle())
            {
                let mut read = EffectState::new(self.of(world, handle), definition);
                read.stacks = i64::from(effect.stack_count());
                read.seconds = effect.time_remaining();
                read.turns = i64::from(effect.turns_remaining());
                read.inhibited = effect.inhibited();
                state.effects.push(read);
            }
        }
        state
    }
}

fn same_effect(left: &EffectState, right: &EffectState) -> bool {
    left.id == right.id
        && left.definition == right.definition
        && left.stacks == right.stacks
        && is_equal_approx(left.seconds, right.seconds)
        && left.turns == right.turns
        && left.inhibited == right.inhibited
}

fn changed_values(before: &[(Rc<str>, f64)], after: &[(Rc<str>, f64)]) -> Vec<(Rc<str>, f64)> {
    let held: BTreeMap<&str, f64> = before.iter().map(|(n, v)| (&**n, *v)).collect();
    after
        .iter()
        .filter(|(name, value)| {
            !held
                .get(&**name)
                .is_some_and(|old| is_equal_approx(*old, *value))
        })
        .cloned()
        .collect()
}

/// What appeared and what is gone between two lists.
fn difference<V: Clone + PartialEq>(before: &[V], after: &[V]) -> (Vec<V>, Vec<V>) {
    let missing = |from: &[V], of: &[V]| {
        of.iter()
            .filter(|value| !from.contains(value))
            .cloned()
            .collect()
    };
    (missing(before, after), missing(after, before))
}

/// The delta that turns `before` into `after`.
pub fn delta_between(before: &NetState, after: &NetState) -> NetState {
    let mut change = NetState::delta();
    change.attributes = changed_values(&before.attributes, &after.attributes);
    change.current_attributes =
        changed_values(&before.current_attributes, &after.current_attributes);
    let counts: BTreeMap<&str, u32> = before.tags.iter().map(|(t, c)| (&**t, *c)).collect();
    change.tags = after
        .tags
        .iter()
        .filter(|(tag, count)| counts.get(&**tag) != Some(count))
        .cloned()
        .collect();
    change.removed_tags = before
        .tags
        .iter()
        .filter(|(tag, _)| !after.tags.iter().any(|(held, _)| held == tag))
        .map(|(tag, _)| Rc::clone(tag))
        .collect();
    (change.abilities, change.revoked_abilities) =
        difference::<DefinitionId>(&before.abilities, &after.abilities);
    (change.running_abilities, change.stopped_abilities) =
        difference(&before.running_abilities, &after.running_abilities);
    (change.cues, change.ended_cues) = difference(&before.cues, &after.cues);
    let held: BTreeMap<u64, &EffectState> =
        before.effects.iter().map(|one| (one.id, one)).collect();
    change.effects = after
        .effects
        .iter()
        .filter(|one| !held.get(&one.id).is_some_and(|old| same_effect(old, one)))
        .cloned()
        .collect();
    change.ended_effects = before
        .effects
        .iter()
        .filter(|one| !after.effects.iter().any(|held| held.id == one.id))
        .map(|one| one.id)
        .collect();
    change
}

/// Take what the authority says about `entity`: all of it, or nothing when
/// any part cannot be taken.
pub fn apply(state: &NetState, world: &mut World, catalog: &Catalog, entity: EntityId) -> bool {
    state.fits_limits() && world.take_state(state, catalog, entity)
}
