//! Conditions on tags that nest, as the compiler writes them and as they are
//! asked of the game's tags.

use super::BindError;
use gas_core::tags::{Operator, TagId, TagQuery, TagQueryExpression};

/// One expression: tags, by their place among those the tree names, and the
/// expressions inside it.
#[derive(Clone, Copy, Debug)]
pub struct TagAsks {
    pub operator: Operator,
    pub tags: &'static [u16],
    pub inner: &'static [TagAsks],
}

fn lowered(asks: &TagAsks, tags: &[TagId]) -> Result<TagQueryExpression, BindError> {
    let found = asks.tags.iter().map(|at| {
        let tag = tags.get(usize::from(*at)).copied();
        tag.ok_or(BindError::Place)
    });
    let inner = asks.inner.iter().map(|inner| lowered(inner, tags));
    Ok(TagQueryExpression {
        operator: asks.operator,
        tags: found.collect::<Result<_, _>>()?,
        expressions: inner.collect::<Result<_, _>>()?,
    })
}

/// The queries of a tree over the tags it was bound to.
pub(super) fn queries(asks: &[TagAsks], tags: &[TagId]) -> Result<Vec<TagQuery>, BindError> {
    let lowered = asks.iter().map(|asks| lowered(asks, tags));
    lowered.map(|root| root.map(TagQuery::new)).collect()
}
