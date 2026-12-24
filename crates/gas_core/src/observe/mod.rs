//! What a person debugging a game reads of one entity, taken at one moment
//! and detached from the world, and the log of what its attributes did.

mod history;

pub use history::{AttributeHistory, Change, DEFAULT_LIMIT};

use crate::attributes::Reading;
use crate::effects::EffectDefinition;
use crate::identity::{AbilityHandle, ActivationId, AttributeId, EffectHandle, EntityId};
use crate::tags::TagId;
use crate::world::{AbilityDefinition, CooldownState, World};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub struct AttributeRow {
    pub id: AttributeId,
    pub base: f64,
    pub current: f64,
}

/// A tag the entity holds, or one it holds only through a child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TagRow {
    pub tag: TagId,
    pub count: u32,
    pub family_count: u32,
}

impl TagRow {
    pub fn is_a_family_only(&self) -> bool {
        self.count == 0 && self.family_count > 0
    }
}

#[derive(Clone)]
pub struct AbilityRow {
    pub handle: AbilityHandle,
    pub definition: Rc<AbilityDefinition>,
    pub level: f64,
    pub active: u32,
    pub cooldown: CooldownState,
}

impl AbilityRow {
    pub fn is_running(&self) -> bool {
        self.active > 0
    }
}

#[derive(Clone, Debug)]
pub struct EffectRow {
    pub handle: Option<EffectHandle>,
    pub definition: Rc<EffectDefinition>,
    pub stacks: u32,
    pub seconds_left: f64,
    pub turns_left: u32,
    pub inhibited: bool,
}

/// The activation scope of one run that has not ended, read through
/// [`World::activation_scopes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScopeRow {
    pub handle: AbilityHandle,
    pub activation: ActivationId,
    /// Whether this run has paid.
    pub committed: bool,
    /// The tasks waiting for this run, a group counted beside its members.
    pub tasks: usize,
}

#[derive(Clone, Default)]
pub struct Observed {
    pub attributes: Vec<AttributeRow>,
    pub tags: Vec<TagRow>,
    pub abilities: Vec<AbilityRow>,
    pub effects: Vec<EffectRow>,
}

impl World {
    /// Everything readable of an entity now; none when it is gone.
    pub fn observe(&self, entity: EntityId) -> Option<Observed> {
        let held = self.tags(entity)?;
        let mut seen = Observed::default();
        for (id, reading) in self.attributes(entity)?.readings() {
            let Reading { base, current, .. } = reading;
            seen.attributes.push(AttributeRow { id, base, current });
        }
        let mut families: Vec<TagId> = Vec::new();
        for (tag, count) in held.tags() {
            seen.tags.push(TagRow {
                tag,
                count: held.count_exact(tag),
                family_count: held.count(tag).max(count),
            });
            for ancestor in self.table().family(tag).skip(1) {
                if !families.contains(&ancestor) {
                    families.push(ancestor);
                }
            }
        }
        for tag in families {
            let (count, family_count) = (held.count_exact(tag), held.count(tag));
            seen.tags.push(TagRow {
                tag,
                count,
                family_count,
            });
        }
        for active in self.effects(entity) {
            seen.effects.push(EffectRow {
                handle: active.handle(),
                definition: Rc::clone(&active.spec().definition),
                stacks: active.stack_count(),
                seconds_left: active.time_remaining(),
                turns_left: active.turns_remaining(),
                inhibited: active.inhibited(),
            });
        }
        for handle in self.abilities(entity) {
            if let Some(grant) = self.ability(handle) {
                seen.abilities.push(AbilityRow {
                    handle,
                    definition: Rc::clone(grant.definition),
                    level: grant.level,
                    active: grant.active_count,
                    cooldown: self.cooldown(handle),
                });
            }
        }
        Some(seen)
    }
}
