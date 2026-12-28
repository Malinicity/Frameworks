//! Why a saved record was not taken, and the names inside one.

use snapshot::SnapshotError;
use std::fmt;

/// A saved record that was not taken. Nothing of it is kept.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LoadError {
    /// Not a readable record: damaged, of another kind or version, or with a value out of range.
    Record(SnapshotError),
    /// A record of the earlier form, written for other content: it names nothing, so only the
    /// content it was signed for can read it.
    Signature,
    /// This content does not name what it holds, so no record can be matched to it.
    Unnamed,
    /// Names the content no longer has, with no row that says where they went.
    Unknown(Vec<String>),
    /// A stack larger than the item now holds.
    Stack { item: String, count: u32, most: u32 },
    /// An item saved with more numbers than it now has.
    State(String),
    /// An item that no longer fits in the grid.
    NoRoom(String),
    /// Heavier than the bag now carries.
    TooHeavy,
    /// More items than the bag now holds.
    TooMany,
    /// An item worn where it no longer goes.
    Slots(String),
}

impl From<SnapshotError> for LoadError {
    fn from(error: SnapshotError) -> Self {
        Self::Record(error)
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Record(error) => {
                out.write_str("the record is damaged, or is not of this kind and version (")?;
                fmt::Debug::fmt(error, out)?;
                out.write_str(")")
            }
            Self::Signature => out.write_str(
                "the record is of an earlier form and was written for other content than this",
            ),
            Self::Unnamed => out.write_str("the content does not name what it holds"),
            Self::Unknown(names) => {
                out.write_str("the content no longer has, and no moved row accounts for: ")?;
                out.write_str(&names.join(", "))
            }
            Self::Stack { item, count, most } => {
                out.write_str("a stack of ")?;
                fmt::Display::fmt(count, out)?;
                out.write_str(" of ")?;
                out.write_str(item)?;
                out.write_str(" is saved and a stack now holds ")?;
                fmt::Display::fmt(most, out)
            }
            Self::State(item) => {
                out.write_str(item)?;
                out.write_str(" is saved with more numbers than it now has")
            }
            Self::NoRoom(item) => {
                out.write_str(item)?;
                out.write_str(" no longer fits in the bag")
            }
            Self::TooHeavy => out.write_str("the items are now heavier than the bag carries"),
            Self::TooMany => out.write_str("the bag now holds fewer items than were saved"),
            Self::Slots(item) => {
                out.write_str(item)?;
                out.write_str(" is worn where it no longer goes")
            }
        }
    }
}
