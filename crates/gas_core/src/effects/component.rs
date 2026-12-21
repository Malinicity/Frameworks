//! The parts an effect is composed of, in the order they were authored.

use super::{EffectDefinition, EffectLink, EffectQuery};
use crate::identity::DefinitionId;
use crate::magnitudes::Scalable;
use crate::tags::{TagId, TagQuery};

/// An effect applied only when both sides qualify.
#[derive(Clone, Debug)]
pub struct Conditional {
    pub effect: EffectLink,
    pub target_query: TagQuery,
    pub source_query: TagQuery,
}

#[derive(Clone, Debug, Default)]
pub struct AdditionalEffects {
    pub on_application: Vec<Conditional>,
    pub on_natural_expiration: Vec<Conditional>,
    pub on_premature_removal: Vec<Conditional>,
    pub on_any_removal: Vec<Conditional>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GrantRemoval {
    /// Cancel a running activation and retire at once.
    #[default]
    CancelAndRemove,
    /// Retire once nothing is running.
    RemoveOnActiveEnd,
    Keep,
}

#[derive(Clone, Debug)]
pub struct AbilityGrant {
    pub ability: DefinitionId,
    pub level: Option<Scalable>,
    pub input: Option<u32>,
    pub removal: GrantRemoval,
}

/// Names the hooks a game registered for a component of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HookId(pub u32);

#[derive(Clone, Debug)]
pub enum Component {
    AssetTags(Vec<TagId>),
    /// Granted to the target while the effect is attached.
    TargetTags(Vec<TagId>),
    Requirements {
        application: TagQuery,
        ongoing: TagQuery,
        removal: TagQuery,
    },
    Chance(f32),
    Custom(HookId),
    BlockAbilities(TagQuery),
    CancelAbilities(TagQuery),
    GrantAbilities(Vec<AbilityGrant>),
    Immunity(EffectQuery),
    RemoveOther(EffectQuery),
    Additional(AdditionalEffects),
}

impl EffectDefinition {
    pub fn asset_tags(&self) -> impl Iterator<Item = TagId> + Clone + '_ {
        self.components
            .iter()
            .flat_map(|component| match component {
                Component::AssetTags(tags) => tags.as_slice(),
                _ => &[],
            })
            .copied()
    }

    pub fn granted_tags(&self) -> impl Iterator<Item = TagId> + Clone + '_ {
        self.components
            .iter()
            .flat_map(|component| match component {
                Component::TargetTags(tags) => tags.as_slice(),
                _ => &[],
            })
            .copied()
    }

    fn requirements(&self) -> Option<(&TagQuery, &TagQuery, &TagQuery)> {
        self.components
            .iter()
            .find_map(|component| match component {
                Component::Requirements {
                    application,
                    ongoing,
                    removal,
                } => Some((application, ongoing, removal)),
                _ => None,
            })
    }

    pub fn ongoing_query(&self) -> Option<&TagQuery> {
        self.requirements()
            .map(|queries| queries.1)
            .filter(|query| !query.is_empty())
    }

    pub fn removal_query(&self) -> Option<&TagQuery> {
        self.requirements()
            .map(|queries| queries.2)
            .filter(|query| !query.is_empty())
    }

    pub fn immunity(&self) -> Option<&EffectQuery> {
        self.components
            .iter()
            .find_map(|component| match component {
                Component::Immunity(query) => Some(query),
                _ => None,
            })
    }

    pub fn remove_other(&self) -> Option<&EffectQuery> {
        self.components
            .iter()
            .find_map(|component| match component {
                Component::RemoveOther(query) => Some(query),
                _ => None,
            })
    }

    pub fn additional(&self) -> Option<&AdditionalEffects> {
        self.components
            .iter()
            .find_map(|component| match component {
                Component::Additional(additional) => Some(additional),
                _ => None,
            })
    }

    /// Components that may appear once.
    pub fn has_duplicate_components(&self) -> bool {
        let once = |component: &Component| {
            matches!(
                component,
                Component::Requirements { .. }
                    | Component::BlockAbilities(_)
                    | Component::Immunity(_)
                    | Component::RemoveOther(_)
                    | Component::Additional(_)
            )
        };
        self.components
            .iter()
            .enumerate()
            .any(|(index, component)| {
                once(component)
                    && self.components.iter().take(index).any(|earlier| {
                        std::mem::discriminant(earlier) == std::mem::discriminant(component)
                    })
            })
    }
}
