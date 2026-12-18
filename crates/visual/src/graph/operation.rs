//! The operations a collection value admits.

use super::DataType;

/// An operation on a collection value. Each one is pure: it reads its inputs
/// and produces a new value.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Operation {
    Length,
    Get,
    Replace,
    Insert,
    Append,
    Remove,
    Contains,
    Union,
    Intersection,
    Difference,
}

impl Operation {
    pub const ALL: [Self; 10] = [
        Self::Length,
        Self::Get,
        Self::Replace,
        Self::Insert,
        Self::Append,
        Self::Remove,
        Self::Contains,
        Self::Union,
        Self::Intersection,
        Self::Difference,
    ];

    /// Whether the operation exists for values of `ty`.
    pub const fn admits(self, ty: DataType) -> bool {
        match ty {
            DataType::List(_) => matches!(
                self,
                Self::Length
                    | Self::Get
                    | Self::Replace
                    | Self::Append
                    | Self::Remove
                    | Self::Contains
            ),
            DataType::Set(_) => matches!(
                self,
                Self::Length
                    | Self::Insert
                    | Self::Remove
                    | Self::Contains
                    | Self::Union
                    | Self::Intersection
                    | Self::Difference
            ),
            DataType::Map(..) => matches!(
                self,
                Self::Length | Self::Get | Self::Insert | Self::Remove | Self::Contains
            ),
            _ => false,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Length => "Length",
            Self::Get => "Get",
            Self::Replace => "Set at",
            Self::Insert => "Insert",
            Self::Append => "Append",
            Self::Remove => "Remove",
            Self::Contains => "Contains",
            Self::Union => "Union",
            Self::Intersection => "Intersection",
            Self::Difference => "Difference",
        }
    }
}
