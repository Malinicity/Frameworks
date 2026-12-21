//! Hierarchical tags: their names, how often each is held, and queries.

mod counts;
mod declarations;
mod query;
mod table;

pub use counts::{Match, TagChange, TagCounts, TagNotice};
pub use declarations::{MAX_REDIRECTS, Resolution, TagDeclarations, format_tag, is_valid_tag};
pub use query::{Operator, TagQuery, TagQueryExpression};
pub use table::{TagId, TagTable};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TagError {
    Empty,
    Malformed,
    Duplicate,
    /// The branch belongs to the named owner.
    Owned(String),
    /// Every number a tag can have is taken.
    Full,
}
