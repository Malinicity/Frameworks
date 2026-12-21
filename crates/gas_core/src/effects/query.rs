//! Which effects a condition picks out.

use super::{Actor, EffectDefinition, EffectSpec};
use crate::identity::{AttributeId, DefinitionId};
use crate::tags::{TagCounts, TagId, TagQuery, TagTable};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InhibitionFilter {
    #[default]
    Any,
    ActiveOnly,
    InhibitedOnly,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EffectQuery {
    pub definition: Option<DefinitionId>,
    pub asset_tags: TagQuery,
    pub granted_tags: TagQuery,
    pub source_tags: TagQuery,
    pub target_tags: TagQuery,
    pub modified_attribute: Option<AttributeId>,
    pub inhibition: InhibitionFilter,
    /// The instigator.
    pub source: Option<Actor>,
}

/// What a query is asked about: an arriving spec, or an active effect.
pub(crate) struct Subject<'a> {
    pub spec: &'a EffectSpec,
    pub granted: &'a [TagId],
    pub inhibited: Option<bool>,
}

fn modifies(definition: &EffectDefinition, attribute: AttributeId) -> bool {
    definition
        .modifiers
        .iter()
        .any(|modifier| modifier.attribute.attribute == attribute)
        || definition
            .executions
            .iter()
            .any(|execution| execution.declared_outputs().contains(&attribute))
}

impl EffectQuery {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn tags_match(
        &self,
        table: &TagTable,
        query: &TagQuery,
        held: impl Iterator<Item = TagId> + Clone,
    ) -> bool {
        query.is_empty() || query.holds_with(|tag| held.clone().any(|one| table.is_a(one, tag)))
    }

    pub(crate) fn matches(
        &self,
        table: &TagTable,
        subject: &Subject<'_>,
        target: &TagCounts,
    ) -> bool {
        let definition = &subject.spec.definition;
        let inhibition = match (self.inhibition, subject.inhibited) {
            (InhibitionFilter::ActiveOnly, Some(inhibited)) => !inhibited,
            (InhibitionFilter::InhibitedOnly, Some(inhibited)) => inhibited,
            _ => true,
        };
        inhibition
            && self
                .definition
                .is_none_or(|wanted| definition.id == Some(wanted))
            && self
                .source
                .is_none_or(|wanted| subject.spec.context.instigator == Some(wanted))
            && self.tags_match(table, &self.asset_tags, subject.spec.asset_tags())
            && self.tags_match(table, &self.granted_tags, subject.granted.iter().copied())
            && self.tags_match(
                table,
                &self.source_tags,
                subject.spec.source_tags().iter().copied(),
            )
            && self.target_tags.matches(target)
            && self
                .modified_attribute
                .is_none_or(|wanted| modifies(definition, wanted))
    }
}
