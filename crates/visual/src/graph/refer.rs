//! The nodes that work on a reference to an object and not on a member of it.

use super::SymbolId;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Refer {
    /// The instance of the class that the function runs as.
    Itself(SymbolId),
    /// Whether a reference to the class names an object that exists.
    Valid(SymbolId),
    /// Whether an object held as the first class is of the second.
    Is(SymbolId, SymbolId),
    /// An object held as the first class, as one of the second when it is.
    Cast(SymbolId, SymbolId),
}

impl Refer {
    /// The classes it names.
    pub const fn classes(self) -> (SymbolId, Option<SymbolId>) {
        match self {
            Self::Itself(class) | Self::Valid(class) => (class, None),
            Self::Is(of, class) | Self::Cast(of, class) => (of, Some(class)),
        }
    }

    /// Whether it takes a place in execution.
    pub const fn runs(self) -> bool {
        matches!(self, Self::Cast(..))
    }

    /// The same over the classes `rename` gives.
    pub fn renamed(self, rename: impl Fn(SymbolId) -> SymbolId) -> Self {
        match self {
            Self::Itself(class) => Self::Itself(rename(class)),
            Self::Valid(class) => Self::Valid(rename(class)),
            Self::Is(of, class) => Self::Is(rename(of), rename(class)),
            Self::Cast(of, class) => Self::Cast(rename(of), rename(class)),
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Itself(_) => "The object this function runs as.",
            Self::Valid(_) => {
                "True when the reference names an object that still exists. It never faults."
            }
            Self::Is(..) => {
                "True when the object exists and is of that class or of one that inherits from it."
            }
            Self::Cast(..) => {
                "Continues through Next with the object as that class when it is one, or through Failed with no object."
            }
        }
    }
}
