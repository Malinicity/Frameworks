//! Questions about a set of tags, as a tree of conditions.

use super::{Match, TagCounts, TagId, TagTable, is_valid_tag};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    AllOf,
    AnyOf,
    NoneOf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagQueryExpression {
    pub operator: Operator,
    pub tags: Vec<TagId>,
    pub expressions: Vec<TagQueryExpression>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagQuery {
    root: Option<TagQueryExpression>,
}

impl TagQueryExpression {
    fn holds(&self, has: &impl Fn(TagId) -> bool) -> bool {
        let mut results = self
            .tags
            .iter()
            .map(|tag| has(*tag))
            .chain(self.expressions.iter().map(|child| child.holds(has)));
        match self.operator {
            Operator::AllOf => results.all(|held| held),
            Operator::AnyOf => results.any(|held| held),
            Operator::NoneOf => !results.any(|held| held),
        }
    }

    fn mentions(&self, tag: TagId) -> bool {
        self.tags.contains(&tag) || self.expressions.iter().any(|child| child.mentions(tag))
    }

    fn visit(&self, named: &mut dyn FnMut(TagId)) {
        self.tags.iter().for_each(|tag| named(*tag));
        for child in &self.expressions {
            child.visit(named);
        }
    }

    fn first_malformed(&self, table: &TagTable) -> Option<TagId> {
        self.tags
            .iter()
            .copied()
            .find(|tag| !table.name(*tag).is_some_and(is_valid_tag))
            .or_else(|| {
                self.expressions
                    .iter()
                    .find_map(|child| child.first_malformed(table))
            })
    }
}

impl TagQuery {
    pub fn new(root: TagQueryExpression) -> Self {
        Self { root: Some(root) }
    }

    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    /// Judge the conditions against any notion of holding a tag.
    pub fn holds_with(&self, has: impl Fn(TagId) -> bool) -> bool {
        self.root.as_ref().is_none_or(|root| root.holds(&has))
    }

    /// Whether any condition names `tag` or a tag above it.
    pub fn mentions(&self, tag: TagId) -> bool {
        self.root.as_ref().is_some_and(|root| root.mentions(tag))
    }

    /// Hear every tag the conditions name.
    pub(crate) fn mentioned_tags(&self, named: &mut dyn FnMut(TagId)) {
        if let Some(root) = &self.root {
            root.visit(named);
        }
    }

    /// An empty query matches anything.
    pub fn matches(&self, counts: &TagCounts) -> bool {
        self.holds_with(|tag| counts.has(tag, Match::Hierarchical))
    }

    pub fn matches_tags(&self, table: &TagTable, held: &[TagId]) -> bool {
        self.holds_with(|tag| table.any_is_a(held, tag))
    }

    /// As a requirement: an empty query is not one, so it is not met.
    pub fn matches_configured(&self, counts: &TagCounts) -> bool {
        !self.is_empty() && self.matches(counts)
    }

    /// The first tag whose name the grammar refuses.
    pub fn validate(&self, table: &TagTable) -> Result<(), TagId> {
        self.root
            .as_ref()
            .and_then(|root| root.first_malformed(table))
            .map_or(Ok(()), Err)
    }
}
